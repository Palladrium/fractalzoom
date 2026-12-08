// ---------------------------------------------------------------------------------------------
// Hilfskernel des Schedulers: Listen anlegen (progressiv) und Dispatch-Größe nachführen.
// Eigenes Bind-Group-Layout: 0 Params, 1 outp, 2 Liste (Ziel), 3 Zähler.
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
    last: u32,
    flags: u32,
    min_level: u32,
    nlevels: u32,
    seq_len: u32,
    pass_count: u32, // pass_mode 3: Zahl der angehängten Pixel (für append_commit)
    pass_mode: u32,
    pad0: u32,       // pass_mode 3: Teil k (Bits 0–15) von nb (Bits 16–31)
}

struct Ctr {
    cur: u32,
    next: atomic<u32>,
    done: atomic<u32>,
    disp: u32,
    ind_x: u32,
    ind_y: u32,
    ind_z: u32,
    stat: atomic<u32>,
}

@group(0) @binding(0) var<uniform> P: Params;
@group(0) @binding(1) var<storage, read_write> outp: array<RawPixel>;
@group(0) @binding(2) var<storage, read_write> list: array<u32>;
@group(0) @binding(3) var<storage, read_write> ctr: Ctr;

const F_PENDING: u32 = 64u;

// pass_mode 0: alle Pixel (und outp auf PENDING), 1: Vorschau (jedes 4. Pixel in x und y,
// outp auf PENDING), 2: der Rest. Reihenfolge deterministisch (Zeilen von oben).
// pass_mode 3: Teil k von nb des Rests – die Streifen zu 4 Zeilen mit (j/4) % nb == k, ohne
// Vorschaupixel –, angehängt an die aktive Liste ab ctr.cur (die Pixel des laufenden Teils bleiben
// aktiv). Danach setzt `append_commit` ctr.cur und die Dispatch-Größe. So bleibt die Zahl aktiver
// Pixel je Dispatch begrenzt (große Bilder: sonst Budget 1, Kosten je Dispatch und Pixel dominieren).
@compute @workgroup_size(64)
fn init_list(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>) {
    let p = gid.y * (nwg.x * 64u) + gid.x;
    let w = P.tile_w;
    let n = w * P.tile_h;
    if (p >= n) {
        return;
    }
    let mode = P.pass_mode;
    if (mode < 2u) {
        outp[p] = RawPixel(0u, 0.0, 0.0, F_PENDING);
    }
    let i = p % w;
    let j = p / w;
    let pw = (w + 3u) / 4u;
    let prev = (i % 4u == 0u) && (j % 4u == 0u);
    if (mode == 0u) {
        list[p] = p;
    } else if (mode == 1u) {
        if (prev) {
            list[(j / 4u) * pw + i / 4u] = p;
        }
    } else if (mode == 2u) {
        if (!prev) {
            var idx = j * w - ((j + 3u) / 4u) * pw + i;
            if (j % 4u == 0u) {
                idx = idx - (i + 3u) / 4u;
            }
            list[idx] = p;
        }
    } else {
        let k = P.pad0 & 0xffffu;
        let nb = max(P.pad0 >> 16u, 1u);
        let s = j / 4u;
        if (prev || s % nb != k) {
            return;
        }
        // Alle früheren Streifen dieses Teils sind voll (nur der letzte des Bildes kann kürzer sein).
        let r = j % 4u;
        var idx = (s / nb) * (4u * w - pw);
        if (r == 0u) {
            idx = idx + i - (i + 3u) / 4u;
        } else {
            idx = idx + (w - pw) + (r - 1u) * w + i;
        }
        list[ctr.cur + idx] = p;
    }
}

fn set_dispatch(nx: u32) {
    let g = (nx + 63u) / 64u;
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

@compute @workgroup_size(1)
fn finalize() {
    let nx = atomicLoad(&ctr.next);
    ctr.cur = nx;
    atomicStore(&ctr.next, 0u);
    ctr.disp = ctr.disp + 1u;
    set_dispatch(nx);
}

// Nach init_list (pass_mode 3): die angehängten Pixel zählen ab jetzt zur aktiven Liste.
@compute @workgroup_size(1)
fn append_commit() {
    let nx = ctr.cur + P.pass_count;
    ctr.cur = nx;
    set_dispatch(nx);
}
