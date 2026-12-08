//! Genauigkeit GPU gegen CPU-Wahrheit: Anteil Pixel mit anderer Iterationszahl und
//! Verteilung des Fehlers der geglätteten Iterationszahl μ = n + frac.

use crate::image::Px;

#[derive(Clone, Debug, Default)]
pub struct Acc {
    pub npix: usize,
    /// GPU nicht fertig (sollte 0 sein)
    pub pending: usize,
    /// anderes n (inkl. innen/außen vertauscht)
    pub diff_n: usize,
    /// |Δn| > 1 oder innen/außen vertauscht
    pub diff_n_big: usize,
    pub max_dn: i64,
    /// |Δμ| über alle beidseitig entkommenen Pixel (also inkl. Pixel mit anderem n)
    pub dmu_mean: f64,
    pub dmu_p50: f64,
    pub dmu_p99: f64,
    pub dmu_max: f64,
    /// Anteil beidseitig entkommener Pixel mit |Δμ| > 0,01 bzw. > 0,1 bzw. > 1
    pub share_001: f64,
    pub share_01: f64,
    pub share_1: f64,
    /// mittleres |Δμ| nur über Pixel mit gleichem n (stetiger Fehleranteil)
    pub dmu_same_mean: f64,
}

fn pct(v: &[f64], q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((v.len() - 1) as f64 * q).round() as usize;
    v[i]
}

pub fn compare(gpu: &[Px], cpu: &[Px]) -> Acc {
    assert_eq!(gpu.len(), cpu.len());
    let mut a = Acc { npix: gpu.len(), ..Default::default() };
    let mut dmu = Vec::with_capacity(gpu.len());
    let mut same_sum = 0.0;
    let mut same_cnt = 0usize;
    for (g, c) in gpu.iter().zip(cpu) {
        if g.n == -2 {
            a.pending += 1;
            continue;
        }
        if g.n != c.n {
            a.diff_n += 1;
            if g.n < 0 || c.n < 0 || (g.n - c.n).abs() > 1 {
                a.diff_n_big += 1;
            }
            if g.n >= 0 && c.n >= 0 {
                a.max_dn = a.max_dn.max((g.n - c.n).abs());
            } else {
                a.max_dn = a.max_dn.max(i64::MAX / 2);
            }
        }
        if g.n >= 0 && c.n >= 0 {
            let d = (g.mu() - c.mu()).abs();
            dmu.push(d);
            if g.n == c.n {
                same_sum += d;
                same_cnt += 1;
            }
        }
    }
    dmu.sort_by(|x, y| x.partial_cmp(y).unwrap());
    let n = dmu.len().max(1) as f64;
    a.dmu_mean = dmu.iter().sum::<f64>() / n;
    a.dmu_p50 = pct(&dmu, 0.5);
    a.dmu_p99 = pct(&dmu, 0.99);
    a.dmu_max = dmu.last().copied().unwrap_or(0.0);
    a.share_001 = dmu.iter().filter(|&&d| d > 0.01).count() as f64 / n;
    a.share_01 = dmu.iter().filter(|&&d| d > 0.1).count() as f64 / n;
    a.share_1 = dmu.iter().filter(|&&d| d > 1.0).count() as f64 / n;
    a.dmu_same_mean = same_sum / same_cnt.max(1) as f64;
    a
}

impl Acc {
    pub fn diff_share(&self) -> f64 {
        self.diff_n as f64 / self.npix.max(1) as f64
    }
    pub fn max_dn_str(&self) -> String {
        if self.max_dn >= i64::MAX / 2 {
            "innen↔außen".into()
        } else {
            self.max_dn.to_string()
        }
    }
    pub fn summary(&self) -> String {
        format!(
            "{} Pixel: anderes n {} ({:.3} %), davon |Δn|>1/innen↔außen {}, max |Δn| {}; |Δμ| Mittel {:.2e}, p50 {:.2e}, p99 {:.2e}, max {:.2e}; |Δμ|>0,01: {:.3} %, >0,1: {:.3} %, >1: {:.3} %{}",
            self.npix,
            self.diff_n,
            100.0 * self.diff_share(),
            self.diff_n_big,
            self.max_dn_str(),
            self.dmu_mean,
            self.dmu_p50,
            self.dmu_p99,
            self.dmu_max,
            100.0 * self.share_001,
            100.0 * self.share_01,
            100.0 * self.share_1,
            if self.pending > 0 { format!(", NICHT FERTIG {}", self.pending) } else { String::new() }
        )
    }
}

/// Aufteilung der Pixel mit anderem n nach der Chaos-Klasse der Wahrheit.
#[derive(Clone, Copy, Debug, Default)]
pub struct ChaosSplit {
    /// Wahrheit ändert sich schon bei ±1e-4 px (Rauschen unter einem Zehntausendstel Pixel)
    pub fine: usize,
    /// Wahrheit ändert sich erst bei ±1e-2 px
    pub coarse: usize,
    /// Wahrheit stabil bei ±1e-2 px: echter Fehler
    pub stable: usize,
}

pub fn split_by_chaos(gpu: &[Px], cpu: &[Px], cls: &[u8]) -> ChaosSplit {
    let mut s = ChaosSplit::default();
    for ((g, c), &k) in gpu.iter().zip(cpu).zip(cls) {
        if g.n != c.n {
            match k {
                2 => s.fine += 1,
                1 => s.coarse += 1,
                _ => s.stable += 1,
            }
        }
    }
    s
}
