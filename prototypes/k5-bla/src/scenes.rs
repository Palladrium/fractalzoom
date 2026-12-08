//! Testorte. Herkunft der Koordinaten: siehe README.md (Abschnitt "Testorte").

use crate::hp::{self, Hp, RefOrbit};
use crate::num::{FloatExp, Real};
use crate::render::View;

#[derive(Clone, Copy, Debug)]
pub enum Coords {
    /// Real- und Imaginärteil als Dezimalstring
    Inline(&'static str, &'static str),
    /// Inhalt einer Datei aus coords/ (Zeilen "re=..." und "im=...", Ausgabe von minibrot_chain.py)
    File(&'static str),
}

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub key: &'static str,
    pub label: &'static str,
    pub coords: Coords,
    pub zoom: &'static str,
    pub maxiter: u64,
    /// Periode des Minibrots laut Newton (nur zur Dokumentation; der Ball-Test findet sie selbst)
    #[allow(dead_code)]
    pub period: Option<u64>,
    /// Für den Vergleich ohne BLA nur jedes k-te Pixel rechnen (k prim, Laufzeit), 1 = alle
    pub ref_stride: usize,
}

pub const SCENES: &[Scene] = &[
    // Flacher Vergleich: Seahorse Valley 1e12 aus examples/python-perturbation (Beispiel 1),
    // Referenz entkommt (kein Minibrot im Bild)
    Scene {
        key: "s1e12",
        label: "Seahorse Valley",
        coords: Coords::Inline("-0.743643887037151", "0.131825904205330"),
        zoom: "1e12",
        maxiter: 5_000,
        period: None,
        ref_stride: 1,
    },
    // Validierungsort aus examples/python-perturbation/validate.py: 3e-28 links neben dem
    // Minibrot der Periode 3038 (Referenz absichtlich NICHT im Minibrot).
    Scene {
        key: "v1e28",
        label: "neben Minibrot p3038",
        coords: Coords::Inline("-0.7436438870371507791816632192617917", "0.1318259042053297501912972631286389"),
        zoom: "1e28",
        maxiter: 40_000,
        period: None,
        ref_stride: 1,
    },
    // ~1e30: Minibrot Periode 3087, Größe 1.45e-31 (find_minibrot.py, Radius 3e-17 um Seahorse)
    Scene {
        key: "m1e30",
        label: "Minibrot p3087",
        coords: Coords::Inline("-0.7436438870371510000452395290768390361", "0.1318259042053301551780591644892843100"),
        zoom: "1e30",
        maxiter: 100_000,
        period: Some(3087),
        ref_stride: 1,
    },
    // 4e40: Minibrot Periode 5060 aus dem Python-Beispiel (README dort)
    Scene {
        key: "m4e40",
        label: "Minibrot p5060",
        coords: Coords::Inline("-0.74364388703715077917733712764865123365606512961", "0.13182590420532975019885386611159802085296335374"),
        zoom: "4e40",
        maxiter: 200_000,
        period: Some(5060),
        ref_stride: 1,
    },
    // ~1e100: Kette ab p5060, Schritt 2 (tools/minibrot_chain.py, alpha 0.75), Größe 3.7e-98
    Scene {
        key: "m1e97",
        label: "Minibrot p20353",
        coords: Coords::File(include_str!("../coords/m1e97.txt")),
        zoom: "1e97",
        maxiter: 1_000_000,
        period: Some(20353),
        ref_stride: 3,
    },
    // ~1e300: Kette ab p5060, Schritt 5, Größe 1.6e-334
    Scene {
        key: "m2e333",
        label: "Minibrot p162952",
        coords: Coords::File(include_str!("../coords/m2e333.txt")),
        zoom: "2e333",
        maxiter: 5_000_000,
        period: Some(162952),
        ref_stride: 97,
    },
    // ~1e750: Kette ab p5060, Schritt 7, Größe 9.3e-757
    Scene {
        key: "m4e755",
        label: "Minibrot p651855",
        coords: Coords::File(include_str!("../coords/m4e755.txt")),
        zoom: "4e755",
        maxiter: 20_000_000,
        period: Some(651855),
        ref_stride: 401,
    },
    // ~1e1000: Kette ab p5060, Schritt 8, Größe 3.0e-1136
    Scene {
        key: "m1e1135",
        label: "Minibrot p1303804",
        coords: Coords::File(include_str!("../coords/m1e1135.txt")),
        zoom: "1e1135",
        maxiter: 50_000_000,
        period: Some(1303804),
        ref_stride: 1009,
    },
];

impl Scene {
    fn coord(&self, which: &str) -> String {
        match self.coords {
            Coords::Inline(re, im) => (if which == "re" { re } else { im }).to_string(),
            Coords::File(text) => text
                .lines()
                .find_map(|l| l.trim().strip_prefix(&format!("{which}=")).map(str::to_string))
                .unwrap_or_else(|| panic!("{}: '{which}=' fehlt", self.key)),
        }
    }
    pub fn re(&self) -> String {
        self.coord("re")
    }
    pub fn im(&self) -> String {
        self.coord("im")
    }
}

pub fn find(key: &str) -> &'static Scene {
    SCENES
        .iter()
        .find(|s| s.key == key)
        .unwrap_or_else(|| panic!("Szene '{key}' unbekannt, vorhanden: {:?}", SCENES.iter().map(|s| s.key).collect::<Vec<_>>()))
}

/// Ab diesem Pixelabstand reicht f64 nicht mehr (wie render.py: 1e-290).
pub fn f64_ok(spacing: FloatExp) -> bool {
    spacing.log2_abs() > (1e-290f64).log2()
}

pub struct Prepared {
    pub bits: usize,
    pub cre: Hp,
    pub cim: Hp,
    pub orbit: RefOrbit,
    pub view: View<FloatExp>,
}

/// Präzision, Mittelpunkt, Pixelabstand und Referenzorbit für ein Bild w×h.
pub fn prepare(s: &Scene, w: usize, h: usize, period_stop: bool) -> Prepared {
    let bits = hp::precision_for_zoom(s.zoom);
    let cre = hp::parse(&s.re(), bits);
    let cim = hp::parse(&s.im(), bits);
    let view = View { width: w, height: h, spacing: hp::pixel_spacing(s.zoom, h) };
    let pr = if period_stop { Some(view.c_max()) } else { None };
    let orbit = hp::reference_orbit(&cre, &cim, s.maxiter as usize, pr);
    Prepared { bits, cre, cim, orbit, view }
}

impl Prepared {
    pub fn view_as<T: Real>(&self) -> View<T> {
        let (m, e) = self.view.spacing.to_mant_exp();
        View { width: self.view.width, height: self.view.height, spacing: T::from_mant_exp(m, e) }
    }
}
