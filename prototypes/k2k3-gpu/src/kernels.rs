//! Zahlentypen auf der GPU: WGSL-Quelltext, Orbit-Packung, Pixelabstand in den Uniform-Parametern.

use crate::hp::RefOrbit;
use crate::num::{Cx, FloatExp, Real};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumType {
    /// f32 ohne Exponenterweiterung
    F32,
    /// f32 mit seltener Skalierung pro Pixel (z = w·2^ep), floatexp nur wo nötig
    F32r,
    /// floatexp: f32-Mantisse + i32-Exponent (gemeinsam für Re/Im), immer normalisiert
    Fexp,
    /// 2×f32 (double-float) + i32-Exponent
    Dfexp,
    /// natives f64 (SHADER_F64)
    F64,
    /// fexp mit BLA-Tabelle (Stretch, nicht in ALL_TYPES)
    FexpBla,
}

pub const ALL_TYPES: [NumType; 5] = [NumType::F32, NumType::F32r, NumType::Fexp, NumType::Dfexp, NumType::F64];

impl NumType {
    pub fn parse(s: &str) -> NumType {
        match s.to_ascii_lowercase().as_str() {
            "f32" => NumType::F32,
            "f32r" | "f32s" | "scaled" => NumType::F32r,
            "fexp" | "floatexp" | "fe" => NumType::Fexp,
            "dfexp" | "df" | "2f32" => NumType::Dfexp,
            "f64" => NumType::F64,
            "fexp+bla" | "fexpbla" | "bla" => NumType::FexpBla,
            _ => panic!("Typ '{s}' unbekannt (f32, f32r, fexp, dfexp, f64)"),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            NumType::F32 => "f32",
            NumType::F32r => "f32r",
            NumType::Fexp => "fexp",
            NumType::Dfexp => "dfexp",
            NumType::F64 => "f64",
            NumType::FexpBla => "fexp+bla",
        }
    }
    pub fn needs_f64(self) -> bool {
        self == NumType::F64
    }
    /// Bytes pro Orbit-Eintrag
    pub fn orbit_stride(self) -> usize {
        match self {
            NumType::F32 => 8,
            NumType::F32r | NumType::Fexp | NumType::FexpBla => 16,
            NumType::Dfexp => 32,
            NumType::F64 => 16,
        }
    }
    /// Kleinster darstellbarer Pixelabstand (log2), unterhalb dessen der Typ nicht mehr funktioniert.
    pub fn min_spacing_log2(self) -> f64 {
        match self {
            NumType::F32 => -126.0,
            NumType::F64 => -1022.0,
            _ => f64::NEG_INFINITY,
        }
    }

    pub fn wgsl(self, use_fma: bool) -> String {
        let prelude = include_str!("shaders/prelude.wgsl");
        let fe = include_str!("shaders/fe.wgsl");
        let body = match self {
            NumType::F32 => include_str!("shaders/f32.wgsl"),
            NumType::F32r => include_str!("shaders/f32r.wgsl"),
            NumType::Fexp => include_str!("shaders/fexp.wgsl"),
            NumType::Dfexp => include_str!("shaders/dfexp.wgsl"),
            NumType::F64 => include_str!("shaders/f64.wgsl"),
            NumType::FexpBla => include_str!("shaders/fexp_bla.wgsl"),
        };
        match self {
            NumType::F32 | NumType::F64 => format!("{prelude}\n{body}"),
            _ => format!("{prelude}\n{fe}\n{body}").replace("USE_FMA_VALUE", if use_fma { "true" } else { "false" }),
        }
    }
}

/// Exponent der Null in den GPU-Formaten (wie ZE in fe.wgsl)
pub const ZE: i32 = -268435456;

/// Zerlegung eines komplexen FloatExp in gemeinsame Mantisse (max |.| in [0.5, 1)) + Exponent,
/// Mantissen als f64 (werden danach auf f32 bzw. 2×f32 gerundet).
pub fn shared_exp(z: Cx<FloatExp>) -> (f64, f64, i32) {
    let (rm, re) = z.re.to_mant_exp();
    let (im, ie) = z.im.to_mant_exp();
    if rm == 0.0 && im == 0.0 {
        return (0.0, 0.0, ZE);
    }
    let e = if rm == 0.0 {
        ie
    } else if im == 0.0 {
        re
    } else {
        re.max(ie)
    };
    let x = <f64 as Real>::from_mant_exp(rm, re - e);
    let y = <f64 as Real>::from_mant_exp(im, ie - e);
    (x, y, e as i32)
}

/// f32-Mantissenpaar normalisieren (nach der Rundung kann max |.| = 1.0 werden)
pub fn fix_f32(x: f32, y: f32, e: i32) -> (f32, f32, i32) {
    let mx = x.abs().max(y.abs());
    if mx >= 1.0 { (x * 0.5, y * 0.5, e + 1) } else { (x, y, e) }
}

/// Pixelabstand als FloatExp (Mantisse in [0.5,1) + Exponent)
pub struct Spacing {
    pub m: f64,
    pub e: i64,
}

impl Spacing {
    pub fn from(fe: FloatExp) -> Spacing {
        let (m, e) = fe.to_mant_exp();
        Spacing { m, e }
    }
    pub fn log2(&self) -> f64 {
        self.m.log2() + self.e as f64
    }
    pub fn to_f64(&self) -> f64 {
        <f64 as Real>::from_mant_exp(self.m, self.e)
    }
}

/// Orbit Z_0..Z_N im GPU-Format des Typs (für f64 mit angehängtem Pixelabstand).
pub fn pack_orbit(ty: NumType, orb: &RefOrbit, sp: &Spacing) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity((orb.z.len() + 1) * ty.orbit_stride());
    for z in &orb.z {
        match ty {
            NumType::F32 => {
                out.extend_from_slice(&(z.re.to_f64() as f32).to_le_bytes());
                out.extend_from_slice(&(z.im.to_f64() as f32).to_le_bytes());
            }
            NumType::F32r | NumType::Fexp | NumType::FexpBla => {
                let (x, y, e) = shared_exp(*z);
                let (x, y, e) = fix_f32(x as f32, y as f32, e);
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                out.extend_from_slice(&e.to_le_bytes());
                out.extend_from_slice(&0i32.to_le_bytes());
            }
            NumType::Dfexp => {
                let (x, y, e) = shared_exp(*z);
                let (hx, hy) = (x as f32, y as f32);
                let (lx, ly) = ((x - hx as f64) as f32, (y - hy as f64) as f32);
                for v in [hx, hy, lx, ly] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                for v in [e, 0, 0, 0] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
            }
            NumType::F64 => {
                out.extend_from_slice(&z.re.to_f64().to_le_bytes());
                out.extend_from_slice(&z.im.to_f64().to_le_bytes());
            }
        }
    }
    if ty == NumType::F64 {
        out.extend_from_slice(&sp.to_f64().to_le_bytes());
        out.extend_from_slice(&0f64.to_le_bytes());
    }
    out
}

/// Uniform-Parameter (muss zu `struct Params` in prelude.wgsl passen)
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    pub width: u32,
    pub height: u32,
    pub maxiter: u32,
    pub budget: u32,
    pub last: u32,
    pub compact: u32,
    pub npts: u32,
    pub flags: u32,
    pub sp_f: [f32; 4],
    pub sp_i: [i32; 4],
}

impl Params {
    pub fn new(ty: NumType, width: u32, height: u32, maxiter: u32, last: u32, npts: u32, sp: &Spacing) -> Params {
        let mut p = Params {
            width,
            height,
            maxiter,
            budget: 1,
            last,
            compact: 1,
            npts,
            flags: 0,
            sp_f: [0.0, 0.0, 0.0, 1.0],
            sp_i: [0; 4],
        };
        match ty {
            NumType::F32 => p.sp_f[0] = sp.to_f64() as f32,
            NumType::F32r | NumType::Fexp | NumType::FexpBla => {
                p.sp_f[0] = sp.m as f32;
                p.sp_i[0] = sp.e as i32;
            }
            NumType::Dfexp => {
                let h = sp.m as f32;
                p.sp_f[0] = h;
                p.sp_f[1] = (sp.m - h as f64) as f32;
                p.sp_i[0] = sp.e as i32;
            }
            NumType::F64 => {}
        }
        p
    }
}
