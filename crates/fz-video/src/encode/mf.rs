//! H.264 in MP4 über den Sink Writer von Windows Media Foundation.
//!
//! - Eingabe NV12 (selbst umgerechnet, BT.709, begrenzter Bereich), Ausgabe H.264 High Profile in MP4.
//! - Reihenfolge der Versuche: Hardware-Encoder mit Einstellungen (VBR, mittlere Bitrate), Hardware ohne
//!   Einstellungen, Software-Encoder von Windows mit/ohne Einstellungen. Schlägt das erste Bild fehl, wird
//!   der nächste Versuch genommen; erst danach meldet die Stufe einen Fehler (→ PNG-Rückfall).
//! - Media Foundation und COM werden je Thread gestartet und beim Ende wieder beendet.

use std::path::Path;

use fz_i18n::tr;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::core::{GUID, HSTRING, Interface};

use super::nv12::{nv12_len, rgba_to_nv12};
use super::{OutputSpec, Sink, bitrate};

/// COM + Media Foundation für die Lebensdauer dieses Objekts (im aktuellen Thread).
pub struct MfRuntime {
    com: bool,
}

impl MfRuntime {
    pub fn start() -> Result<MfRuntime, String> {
        // SAFETY: Initialisierung im eigenen Thread; Gegenstücke in Drop.
        unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let com = hr.is_ok();
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                if com {
                    CoUninitialize();
                }
                return Err(fz_i18n::trf!("Media Foundation startet nicht: {}", e.message()));
            }
            Ok(MfRuntime { com })
        }
    }
}

impl Drop for MfRuntime {
    fn drop(&mut self) {
        // SAFETY: passend zu MFStartup/CoInitializeEx aus start().
        unsafe {
            let _ = MFShutdown();
            if self.com {
                CoUninitialize();
            }
        }
    }
}

fn err(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
    move |e| {
        format!(
            "{what}: {} (0x{:08X})",
            e.message().trim(),
            e.code().0 as u32
        )
    }
}

fn pack(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | lo as u64
}

/// Ein Versuch: (Hardware erlaubt, Encoder-Einstellungen setzen).
const ATTEMPTS: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];

pub(crate) struct MfSink {
    writer: Option<IMFSinkWriter>,
    stream: u32,
    spec: OutputSpec,
    encoder: String,
    hardware: bool,
    next_attempt: usize,
    frames: u64,
    // zuletzt freigeben (Felder werden in Deklarationsreihenfolge freigegeben)
    _rt: MfRuntime,
}

impl MfSink {
    pub fn open(spec: &OutputSpec) -> Result<MfSink, String> {
        let rt = MfRuntime::start()?;
        let mut last = String::new();
        for (i, (hw, params)) in ATTEMPTS.iter().enumerate() {
            match create_writer(spec, *hw, *params) {
                Ok((writer, stream)) => {
                    let (name, is_hw) = encoder_name(&writer, stream);
                    let hardware = is_hw.unwrap_or(*hw);
                    return Ok(MfSink {
                        writer: Some(writer),
                        stream,
                        spec: spec.clone(),
                        encoder: name,
                        hardware,
                        next_attempt: i + 1,
                        frames: 0,
                        _rt: rt,
                    });
                }
                Err(e) => {
                    log::info!(
                        "Media Foundation, Versuch {i} (Hardware {hw}, Einstellungen {params}): {e}"
                    );
                    last = e;
                }
            }
        }
        let _ = std::fs::remove_file(&spec.path);
        Err(last)
    }

    pub fn describe(&self) -> String {
        let hw = if self.hardware {
            "Hardware"
        } else {
            "Software"
        };
        if self.encoder.is_empty() {
            fz_i18n::trf!("H.264 über Media Foundation ({})", hw)
        } else {
            fz_i18n::trf!("H.264 über Media Foundation: {} ({})", self.encoder, hw)
        }
    }

    fn write_inner(&mut self, index: u32, rgba: &[u8]) -> Result<(), String> {
        let writer = self.writer.as_ref().ok_or(tr("Sink Writer ist geschlossen"))?;
        let (w, h) = (self.spec.width, self.spec.height);
        let len = nv12_len(w, h) as u32;
        let fps = self.spec.fps.max(1) as i64;
        // SAFETY: Puffer wird gesperrt, genau `len` Byte beschrieben und wieder entsperrt.
        unsafe {
            let buf = MFCreateMemoryBuffer(len).map_err(err(tr("Puffer")))?;
            let mut p: *mut u8 = std::ptr::null_mut();
            buf.Lock(&mut p, None, None)
                .map_err(err(tr("Puffer sperren")))?;
            if p.is_null() {
                let _ = buf.Unlock();
                return Err(tr("Puffer sperren: Nullzeiger").into());
            }
            rgba_to_nv12(rgba, w, h, std::slice::from_raw_parts_mut(p, len as usize));
            buf.Unlock().map_err(err(tr("Puffer entsperren")))?;
            buf.SetCurrentLength(len).map_err(err(tr("Pufferlänge")))?;
            let sample = MFCreateSample().map_err(err("Sample"))?;
            sample.AddBuffer(&buf).map_err(err("Sample"))?;
            let t0 = index as i64 * 10_000_000 / fps;
            let t1 = (index as i64 + 1) * 10_000_000 / fps;
            sample.SetSampleTime(t0).map_err(err(tr("Zeitstempel")))?;
            sample.SetSampleDuration(t1 - t0).map_err(err(tr("Dauer")))?;
            writer
                .WriteSample(self.stream, &sample)
                .map_err(err(tr("Bild schreiben")))?;
        }
        self.frames += 1;
        Ok(())
    }
}

impl Sink for MfSink {
    fn write(&mut self, index: u32, rgba: &[u8]) -> Result<(), String> {
        let first = self.frames == 0;
        let mut res = self.write_inner(index, rgba);
        // Erstes Bild fehlgeschlagen: nächste Variante (z. B. Software statt Hardware)
        while res.is_err() && first && self.next_attempt < ATTEMPTS.len() {
            let e = res.clone().unwrap_err();
            log::info!("Media Foundation: erstes Bild fehlgeschlagen ({e}), nächster Versuch");
            self.writer = None;
            let _ = std::fs::remove_file(&self.spec.path);
            let (hw, params) = ATTEMPTS[self.next_attempt];
            self.next_attempt += 1;
            match create_writer(&self.spec, hw, params) {
                Ok((writer, stream)) => {
                    let (name, is_hw) = encoder_name(&writer, stream);
                    self.encoder = name;
                    self.hardware = is_hw.unwrap_or(hw);
                    self.writer = Some(writer);
                    self.stream = stream;
                    res = self.write_inner(index, rgba);
                }
                Err(e2) => res = Err(format!("{e}; {e2}")),
            }
        }
        res
    }

    fn finish(&mut self) -> Result<(), String> {
        let writer = self.writer.take().ok_or(tr("Sink Writer ist geschlossen"))?;
        // SAFETY: gültiger Sink Writer, einmalig abgeschlossen.
        unsafe { writer.Finalize() }.map_err(err(tr("MP4 abschließen")))
    }

    fn abort(&mut self) {
        self.writer = None;
        let _ = std::fs::remove_file(&self.spec.path);
    }
}

impl Drop for MfSink {
    fn drop(&mut self) {
        self.writer = None;
    }
}

fn video_type(subtype: &GUID, spec: &OutputSpec) -> Result<IMFMediaType, String> {
    // SAFETY: frisch erzeugter Medientyp, nur Attribute setzen.
    unsafe {
        let t = MFCreateMediaType().map_err(err(tr("Medientyp")))?;
        let set = |r: windows::core::Result<()>| r.map_err(err(tr("Medientyp")));
        set(t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video))?;
        set(t.SetGUID(&MF_MT_SUBTYPE, subtype))?;
        set(t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32))?;
        set(t.SetUINT64(&MF_MT_FRAME_SIZE, pack(spec.width, spec.height)))?;
        set(t.SetUINT64(&MF_MT_FRAME_RATE, pack(spec.fps, 1)))?;
        set(t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1)))?;
        set(t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32))?;
        set(t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32))?;
        set(t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32))?;
        set(t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32))?;
        Ok(t)
    }
}

/// Erzeugt und startet einen Sink Writer. Rückgabe: Writer und Stream-Index.
fn create_writer(
    spec: &OutputSpec,
    hardware: bool,
    params: bool,
) -> Result<(IMFSinkWriter, u32), String> {
    let _ = std::fs::remove_file(&spec.path);
    let rate = bitrate(spec.width, spec.height, spec.fps, spec.quality);
    // SAFETY: Aufrufe der Media-Foundation-API mit gültigen, lokal erzeugten Objekten.
    unsafe {
        let mut attrs: Option<IMFAttributes> = None;
        MFCreateAttributes(&mut attrs, 4).map_err(err(tr("Attribute")))?;
        let attrs = attrs.ok_or(tr("Attribute: leer"))?;
        attrs
            .SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, hardware as u32)
            .map_err(err(tr("Attribute")))?;
        attrs
            .SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)
            .map_err(err(tr("Attribute")))?;
        let url = HSTRING::from(spec.path.as_path());
        let writer = MFCreateSinkWriterFromURL(&url, None::<&IMFByteStream>, &attrs)
            .map_err(err("Sink Writer"))?;

        let out = video_type(&MFVideoFormat_H264, spec)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, rate)
            .map_err(err(tr("Ausgabetyp")))?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)
            .map_err(err(tr("Ausgabetyp")))?;
        let stream = writer.AddStream(&out).map_err(err(tr("H.264-Ausgabe")))?;

        let inp = video_type(&MFVideoFormat_NV12, spec)?;
        inp.SetUINT32(&MF_MT_DEFAULT_STRIDE, spec.width)
            .map_err(err(tr("Eingabetyp")))?;
        let enc_params = if params {
            let mut p: Option<IMFAttributes> = None;
            MFCreateAttributes(&mut p, 4).map_err(err(tr("Encoder-Einstellungen")))?;
            let p = p.ok_or(tr("Encoder-Einstellungen: leer"))?;
            let s = |g: &GUID, v: u32| p.SetUINT32(g, v).map_err(err(tr("Encoder-Einstellungen")));
            s(
                &CODECAPI_AVEncCommonRateControlMode,
                eAVEncCommonRateControlMode_UnconstrainedVBR.0 as u32,
            )?;
            s(&CODECAPI_AVEncCommonMeanBitRate, rate)?;
            s(&CODECAPI_AVEncCommonQualityVsSpeed, 60)?;
            if !hardware {
                s(
                    &CODECAPI_AVEncNumWorkerThreads,
                    spec.threads.clamp(1, 64) as u32, // Grenze des Encoders, nicht des Programms
                )?;
            }
            Some(p)
        } else {
            None
        };
        writer
            .SetInputMediaType(stream, &inp, enc_params.as_ref())
            .map_err(err(tr("NV12-Eingabe")))?;
        writer.BeginWriting().map_err(err(tr("Start")))?;
        Ok((writer, stream))
    }
}

/// Name des Encoder-MFTs (z. B. „NVIDIA H.264 Encoder MFT“) und ob er Hardware ist (falls erkennbar).
fn encoder_name(writer: &IMFSinkWriter, stream: u32) -> (String, Option<bool>) {
    // SAFETY: nur lesende Abfragen an gültigen Objekten.
    unsafe {
        let Ok(ex) = writer.cast::<IMFSinkWriterEx>() else {
            return (String::new(), None);
        };
        for i in 0..8 {
            let mut cat = GUID::zeroed();
            let mut t: Option<IMFTransform> = None;
            if ex
                .GetTransformForStream(stream, i, Some(&mut cat), &mut t)
                .is_err()
            {
                break;
            }
            if cat != MFT_CATEGORY_VIDEO_ENCODER {
                continue;
            }
            let Some(t) = t else { continue };
            let Ok(a) = t.GetAttributes() else {
                return (String::new(), None);
            };
            let is_hw = a.GetStringLength(&MFT_ENUM_HARDWARE_URL_Attribute).is_ok();
            let get = |key: &GUID| -> Option<String> {
                let n = a.GetStringLength(key).ok()?;
                let mut buf = vec![0u16; n as usize + 1];
                a.GetString(key, &mut buf, None).ok()?;
                Some(String::from_utf16_lossy(&buf[..n as usize]))
            };
            let vendor = get(&MFT_ENUM_HARDWARE_VENDOR_ID_Attribute).map(|v| {
                let v = v.to_ascii_uppercase();
                if v.contains("10DE") {
                    "NVIDIA".to_string()
                } else if v.contains("1002") || v.contains("1022") {
                    "AMD".to_string()
                } else if v.contains("8086") {
                    "Intel".to_string()
                } else {
                    v
                }
            });
            let name = get(&MFT_FRIENDLY_NAME_Attribute)
                .or_else(|| vendor.map(|v| fz_i18n::trf!("{}-Encoder", v)))
                .unwrap_or_else(|| {
                    if is_hw {
                        String::new()
                    } else {
                        "Microsoft H.264 Encoder".into()
                    }
                });
            return (name, Some(is_hw));
        }
        (String::new(), None)
    }
}

/// Eckdaten einer MP4-Datei (zum Prüfen; liest die komprimierten Bilder, ohne zu dekodieren).
#[derive(Clone, Debug, PartialEq)]
pub struct Mp4Info {
    pub width: u32,
    pub height: u32,
    pub is_h264: bool,
    pub frames: u64,
    /// Zeitstempel des letzten Bildes + eine Bilddauer (Sekunden).
    pub duration_s: f64,
}

/// Liest eine MP4-Datei mit dem Source Reader von Media Foundation.
pub fn inspect_mp4(path: &Path) -> Result<Mp4Info, String> {
    let _rt = MfRuntime::start()?;
    // SAFETY: Source Reader auf einer lokalen Datei, nur lesend.
    unsafe {
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), None::<&IMFAttributes>)
            .map_err(err("Datei öffnen"))?;
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let mt = reader
            .GetCurrentMediaType(stream)
            .map_err(err("Medientyp"))?;
        let sub = mt.GetGUID(&MF_MT_SUBTYPE).map_err(err("Medientyp"))?;
        let fs = mt.GetUINT64(&MF_MT_FRAME_SIZE).map_err(err("Bildgröße"))?;
        let fr = mt.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(pack(30, 1));
        let (num, den) = ((fr >> 32) as f64, (fr & 0xFFFF_FFFF).max(1) as f64);
        let mut frames = 0u64;
        let mut last_ts = 0i64;
        loop {
            let mut flags = 0u32;
            let mut ts = 0i64;
            let mut sample: Option<IMFSample> = None;
            reader
                .ReadSample(
                    stream,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut ts),
                    Some(&mut sample),
                )
                .map_err(err("Lesen"))?;
            if sample.is_some() {
                frames += 1;
                last_ts = last_ts.max(ts);
            }
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                break;
            }
            if frames > 10_000_000 {
                return Err("Zu viele Bilder".into());
            }
        }
        drop(reader);
        Ok(Mp4Info {
            width: (fs >> 32) as u32,
            height: (fs & 0xFFFF_FFFF) as u32,
            is_h264: sub == MFVideoFormat_H264,
            frames,
            duration_s: last_ts as f64 * 1e-7 + if num > 0.0 { den / num } else { 0.0 },
        })
    }
}
