// ---------------------------------------------------------------------------------------------
// Gemeinsamer Rahmen aller Iterations-Kernel (Deep und Standard).
//
// Fortsetzbar: Der Zustand jedes Pixels liegt in `state` (Index = Pixelindex der Kachel).
// Jeder Dispatch rechnet höchstens P.budget Schritte pro Pixel. Die aktiven Pixel stehen in
// `list_cur` (Pixelindizes); wer nicht fertig wird, hängt sich per atomicAdd an `list_next`.
// `finalize` (util.wgsl) setzt danach die Größe des nächsten indirekten Dispatches.
// Fertige Pixel schreiben ihr RawPixel nach `outp` und zählen `ctr.done` hoch.
// ---------------------------------------------------------------------------------------------

struct RawPixel {
    n: u32,
    frac: f32,
    de: f32,
    flags: u32,
}

struct Params {
    tile_w: u32,
    tile_h: u32,
    tile_x: u32,
    tile_y: u32,
    full_w: u32,
    full_h: u32,
    maxiter: u32,
    budget: u32,
    last: u32,      // Rebasing-Index (Ende der Referenz)
    flags: u32,     // Bit 0: DE, Bit 1: Julia
    min_level: u32, // BLA: unterste Ebene (log2 der Sprunglänge)
    nlevels: u32,   // BLA: Zahl der Ebenen (0 = keine Tabelle)
    seq_len: u32,   // Lyapunov: Länge der Folge
    pass_count: u32,
    pass_mode: u32,
    pad0: u32,
    sp: vec4<f32>,     // Pixelabstand: Mantisse hi, lo; z = one (1.0, Compiler-Schutz); w = log2(Abstand)
    rot: vec4<f32>,    // cos hi, sin hi, cos lo, sin lo
    roff: vec4<f32>,   // Referenz − Mitte: re hi, im hi, re lo, im lo (Exponent in ie.y)
    center: vec4<f32>, // Standard-Weg: Mitte re hi, im hi, re lo, im lo
    jc: vec4<f32>,     // Julia-Parameter c (re, im), zw frei
    prm: vec4<f32>,    // Formelparameter 0..3
    esc: vec4<f32>,    // R², ln R, 1/ln d (0: keine Glättung), d
    ie: vec4<i32>,     // x: Exponent Pixelabstand, y: Exponent Referenzversatz
    seq: array<vec4<u32>, 2>,  // Lyapunov: Bit k = 1 heißt S[k] = 'B'
    bla: array<vec4<u32>, 16>, // BLA-Ebene k: (Offset, Anzahl) in bla[k/2].xy bzw. .zw
    // Referenzsatz (ADR 005, Julia-Modus): zweite Spur im Orbitpuffer ab tr.x (0xffffffff: keine),
    // letzter Index tr.y, BLA-Ebenen tr.z, unterste Ebene tr.w; Rebasing auf Index rb.x
    tr: vec4<u32>,
    rb: vec4<u32>,
    lam: vec4<f32>,             // Lambda-Julia: 1/k (re, im)
    bla1: array<vec4<u32>, 16>, // BLA-Ebenen der zweiten Spur
    // P5 (v2-funktionen.md §1.7, §5, §8): x = avail (gültige Orbiteinträge der Startspur beim Strom),
    // y = 1: Referenz fertig (ohne Strom immer 1), z = Rücksprungziel n₀ der Zyklus-Schleife
    // (0xffffffff: keine), w frei
    st: vec4<u32>,
    lpm: vec4<f32>, // Δ der Zyklus-Schleife: Mantissen re hi, im hi, re lo, im lo
    lpe: vec4<i32>, // Δ: Exponenten re, im; z, w frei
    sx: vec4<f32>,  // Stripe: x = Dichte s (ganzzahlig), y = 1 − α (1: klassisch), z = α, w frei
}

struct Ctr {
    cur: u32,            // aktive Einträge in list_cur
    next: atomic<u32>,   // Überlebende (Kompaktierung)
    done: atomic<u32>,   // fertige Pixel (gesamt)
    disp: u32,           // Zahl der Dispatches
    ind_x: u32,          // indirekte Dispatch-Argumente (Offset 16)
    ind_y: u32,
    ind_z: u32,
    stat: atomic<u32>,   // Statistik (langsame Schritte, BLA-Sprünge; gesättigt egal)
}

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(2) var<storage, read_write> state: array<ST>;
@group(0) @binding(3) var<storage, read_write> outp: array<RawPixel>;
@group(0) @binding(4) var<storage, read> list_cur: array<u32>;
@group(0) @binding(5) var<storage, read_write> list_next: array<u32>;
@group(0) @binding(6) var<storage, read_write> ctr: Ctr;

const WG: u32 = 64u;
const LN2: f32 = 0.6931471805599453;
const F_ESCAPED: u32 = 1u;
const F_INTERIOR: u32 = 2u;
const F_CONVERGED: u32 = 4u;
const F_DE_VALID: u32 = 8u;
const F_LYAPUNOV: u32 = 16u;
const F_PENDING: u32 = 64u;
const F_INTERIOR_EARLY: u32 = 128u;
const ROOT_SHIFT: u32 = 8u;
const PF_DE: u32 = 1u;
const PF_JULIA: u32 = 2u;

// Compiler-Schutz für fehlerfreie Transformationen (ADR 002): 1.0 aus dem Uniform-Puffer.
var<private> ONE: f32;

fn slot_index(wid: vec3<u32>, nwg: vec3<u32>, li: u32) -> u32 {
    return (wid.y * nwg.x + wid.x) * WG + li;
}

// 2^k über die Exponentbits, k in [-126, 127]
fn p2(k: i32) -> f32 {
    return bitcast<f32>(u32(k + 127) << 23u);
}

// 2^-k über die Exponentbits, k in [-127, 126]. Ohne Negation: FXC (DX12) erzeugt für
// p2(-x) mit Ganzzahl-Negation ungültigen Bytecode (interner Compilerfehler, Messung K10).
fn p2n(k: i32) -> f32 {
    return bitcast<f32>(u32(127 - k) << 23u);
}

// 2^k, 0 für k < -126, gekappt bei 2^127
fn p2c(k: i32) -> f32 {
    if (k < -126) {
        return 0.0;
    }
    return p2(min(k, 127));
}

fn is_finite(x: f32) -> bool {
    return (bitcast<u32>(x) & 0x7f800000u) != 0x7f800000u;
}

// Exponent e mit |x| in [2^(e-1), 2^e) (x normal, ≠ 0)
fn exp_of(x: f32) -> i32 {
    return i32((bitcast<u32>(x) >> 23u) & 0xffu) - 126;
}

// Pixelversatz von der Bildmitte in Pixeln (Imaginärteil nach oben), Kachel im Gesamtbild.
fn pixel_delta(p: u32) -> vec2<f32> {
    let i = p % P.tile_w;
    let j = p / P.tile_w;
    let x = f32(P.tile_x + i) + 0.5 - 0.5 * f32(P.full_w);
    let y = 0.5 * f32(P.full_h) - (f32(P.tile_y + j) + 0.5);
    return vec2<f32>(x, y);
}

// gedrehter Versatz (f32)
fn rotate_f32(d: vec2<f32>) -> vec2<f32> {
    let c = P.rot.x;
    let s = P.rot.y;
    return vec2<f32>(d.x * c - d.y * s, d.x * s + d.y * c);
}

// Glättung: frac = 1 − ln(ln|z| / ln R) / ln d, aus ln|z|²
fn smooth_frac(ln_z2: f32) -> f32 {
    if (P.esc.z == 0.0) {
        return 0.0;
    }
    return 1.0 - log(max(0.5 * ln_z2 / P.esc.y, 1e-30)) * P.esc.z;
}

fn finish(p: u32, n: u32, frac: f32, de: f32, flags: u32) {
    outp[p] = RawPixel(n, frac, de, flags);
    atomicAdd(&ctr.done, 1u);
}

fn keep(p: u32) {
    let i = atomicAdd(&ctr.next, 1u);
    list_next[i] = p;
}

// ---- Spuren des Referenzsatzes (ADR 005) -----------------------------------------------------
// Der Zustand trägt den globalen Orbitindex m; die Spur folgt aus m ≥ P.tr.x.

fn on_track1(m: u32) -> bool {
    return m >= P.tr.x;
}

// letzter Index (Rebasing spätestens hier) der Spur von m
fn track_last(m: u32) -> u32 {
    return select(P.last, P.tr.y, on_track1(m));
}

// erster Index der Spur von m
fn track_base(m: u32) -> u32 {
    return select(0u, P.tr.x, on_track1(m));
}

// Lambda (ADR 005): |½ − w·ic|² für die volle Bahn w = c(½ − z) und ic = 1/c (f32; beim Entkommen
// ist w makroskopisch). NaN bei c = 0: nie entkommen (wie V1).
fn lambda_norm(w: vec2<f32>, ic: vec2<f32>) -> f32 {
    let z = vec2<f32>(0.5 - (w.x * ic.x - w.y * ic.y), -(w.x * ic.y + w.y * ic.x));
    return dot(z, z);
}
