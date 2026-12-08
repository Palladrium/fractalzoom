// ---------------------------------------------------------------------------
// Gemeinsamer Teil aller Iterations-Kernel (K2/K3).
//
// Fortsetzbar: Der Zustand jedes Pixels (z, n, Referenzindex m, fertig-Flag) liegt in `state`.
// Jeder Dispatch rechnet höchstens P.budget Perturbationsschritte pro Pixel und speichert den
// Zustand zurück. Die Liste der noch aktiven Slots wird optional kompaktiert (P.compact = 1):
// Überlebende hängen sich per atomicAdd an `list_next` an, `finalize` setzt danach die
// Größe des nächsten (indirekten) Dispatches. Alle Schleifen sind durch P.budget begrenzt.
//
// Die Typ-Datei liefert: struct ORB (Referenzorbit-Eintrag), struct ST (Pixelzustand) und
// die Funktion `iterate`.
// ---------------------------------------------------------------------------

struct Params {
    width: u32,
    height: u32,
    maxiter: u32,
    budget: u32,
    last: u32,      // Index des letzten Orbit-Eintrags (Orbitlänge - 1)
    compact: u32,   // 1 = aktive Liste kompaktieren
    npts: u32,      // Anzahl Slots
    flags: u32,
    sp_f: vec4<f32>, // Pixelabstand: f32-Wert bzw. Mantisse (hi, lo)
    sp_i: vec4<i32>, // Pixelabstand: Exponent
}

struct Out {
    n: i32,     // Fluchtiteration, -1 = innen (maxiter), -2 = noch offen
    frac: f32,  // geglätteter Anteil: mu = n + frac
}

struct Ctr {
    cur: u32,            // aktive Slots im laufenden Dispatch
    next: atomic<u32>,   // Überlebende (Kompaktierung)
    done: atomic<u32>,   // fertige Pixel (gesamt)
    disp: u32,           // Anzahl Dispatches (von finalize gezählt)
    ind_x: u32,          // indirekte Dispatch-Argumente (Offset 16)
    ind_y: u32,
    ind_z: u32,
    slow: atomic<u32>,   // Statistik (z. B. langsame Schritte in f32r, gesättigt)
}

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read> orbit: array<ORB>;
@group(0) @binding(2) var<storage, read_write> state: array<ST>;
@group(0) @binding(3) var<storage, read_write> outp: array<Out>;
@group(0) @binding(4) var<storage, read> list_cur: array<u32>;
@group(0) @binding(5) var<storage, read_write> list_next: array<u32>;
@group(0) @binding(6) var<storage, read_write> ctr: Ctr;
@group(0) @binding(7) var<storage, read> pix: array<u32>;

const WG: u32 = 64u;
const R2: f32 = 1.0e6;          // Fluchtradius 1000 (wie k5)
const LN_R: f32 = 6.907755279;  // ln 1000
const LN2: f32 = 0.6931471806;

fn slot_of(wid: vec3<u32>, nwg: vec3<u32>, li: u32) -> u32 {
    return (wid.y * nwg.x + wid.x) * WG + li;
}

// Abstand des Pixels von der Bildmitte in Pixeln (halbzahlig, exakt), Zeile 0 oben (wie k5 View::dc)
fn pixel_offset(p: u32) -> vec2<f32> {
    let i = p % P.width;
    let j = p / P.width;
    return vec2<f32>(f32(i) - 0.5 * f32(P.width - 1u), 0.5 * f32(P.height - 1u) - f32(j));
}

// geglätteter Anteil aus ln|X|²: 1 - log2(ln|X| / ln R)
fn frac_from_ln2(ln_x2: f32) -> f32 {
    return 1.0 - log2(0.5 * ln_x2 / LN_R);
}

fn finish(slot: u32, n: i32, frac: f32) {
    outp[slot] = Out(n, frac);
    atomicAdd(&ctr.done, 1u);
}

fn keep(slot: u32) {
    if (P.compact == 1u) {
        let i = atomicAdd(&ctr.next, 1u);
        list_next[i] = slot;
    }
}

// 2^k als f32 über die Exponentbits, k in [-126, 127]
fn p2(k: i32) -> f32 {
    return bitcast<f32>(u32(k + 127) << 23u);
}

// 2^k, 0 für k < -126, gekappt bei 2^127
fn p2c(k: i32) -> f32 {
    if (k < -126) {
        return 0.0;
    }
    return p2(min(k, 127));
}

@compute @workgroup_size(1)
fn finalize() {
    if (P.compact == 1u) {
        ctr.cur = atomicLoad(&ctr.next);
    }
    atomicStore(&ctr.next, 0u);
    ctr.disp = ctr.disp + 1u;
    let g = (ctr.cur + WG - 1u) / WG;
    if (g == 0u) {
        ctr.ind_x = 0u;
        ctr.ind_y = 1u;
    } else {
        let gx = min(g, 32768u);
        ctr.ind_x = gx;
        ctr.ind_y = (g + gx - 1u) / gx;
    }
    ctr.ind_z = 1u;
}
