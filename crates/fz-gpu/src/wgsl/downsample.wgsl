// Supersampling: Mittelung in linearem Licht (Gegenstück zu fz_color::downsample_rgba8).
// ds_rgba8 schreibt eine Rgba8Unorm-Speichertextur, ds_rgba16 einen Puffer mit 16-Bit-sRGB-Werten
// (zwei Kanäle je u32: r | g<<16, b | a<<16).

struct DParams {
    w: u32,      // Größe des Ergebnisses
    h: u32,
    f: u32,      // Faktor
    pad: u32,
}

@group(0) @binding(0) var<uniform> D: DParams;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var<storage, read> lin: array<f32, 256>;
@group(0) @binding(3) var dst: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(4) var<storage, read_write> out16: array<u32>;

fn lin_to_srgb_f(l: f32) -> f32 {
    if (l <= 0.0031308) {
        return l * 12.92;
    }
    return 1.055 * pow(l, 1.0 / 2.4) - 0.055;
}

fn average(ox: u32, oy: u32) -> vec4<f32> {
    let f = D.f;
    var acc = vec4<f32>(0.0);
    for (var sy = 0u; sy < f; sy = sy + 1u) {
        for (var sx = 0u; sx < f; sx = sx + 1u) {
            let c = textureLoad(src, vec2<i32>(i32(ox * f + sx), i32(oy * f + sy)), 0);
            let r = u32(round(c.x * 255.0));
            let g = u32(round(c.y * 255.0));
            let b = u32(round(c.z * 255.0));
            acc = acc + vec4<f32>(lin[r], lin[g], lin[b], round(c.w * 255.0));
        }
    }
    return acc * (1.0 / f32(f * f));
}

@compute @workgroup_size(8, 8)
fn ds_rgba8(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= D.w || gid.y >= D.h) {
        return;
    }
    let a = average(gid.x, gid.y);
    var o: vec4<f32>;
    o.x = min(floor(lin_to_srgb_f(clamp(a.x, 0.0, 1.0)) * 255.0 + 0.5), 255.0);
    o.y = min(floor(lin_to_srgb_f(clamp(a.y, 0.0, 1.0)) * 255.0 + 0.5), 255.0);
    o.z = min(floor(lin_to_srgb_f(clamp(a.z, 0.0, 1.0)) * 255.0 + 0.5), 255.0);
    o.w = min(floor(a.w + 0.5), 255.0);
    textureStore(dst, vec2<i32>(i32(gid.x), i32(gid.y)), o / 255.0);
}

@compute @workgroup_size(8, 8)
fn ds_rgba16(@builtin(global_invocation_id) gid: vec3<u32>) {
    if (gid.x >= D.w || gid.y >= D.h) {
        return;
    }
    let a = average(gid.x, gid.y);
    let r = u32(floor(lin_to_srgb_f(clamp(a.x, 0.0, 1.0)) * 65535.0 + 0.5));
    let g = u32(floor(lin_to_srgb_f(clamp(a.y, 0.0, 1.0)) * 65535.0 + 0.5));
    let b = u32(floor(lin_to_srgb_f(clamp(a.z, 0.0, 1.0)) * 65535.0 + 0.5));
    let al = u32(floor(a.w / 255.0 * 65535.0 + 0.5));
    let i = (gid.y * D.w + gid.x) * 2u;
    out16[i] = min(r, 65535u) | (min(g, 65535u) << 16u);
    out16[i + 1u] = min(b, 65535u) | (min(al, 65535u) << 16u);
}
