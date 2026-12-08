// Selbsttest der fehlerfreien Transformationen auf dem Gerät (Beträge von a und b zufällig
// in beiden Reihenfolgen).
// res[2i]   = (p, fma(a, b, -p), Dekker-Fehler (geschützt), s)
// res[2i+1] = (two_sum ungeschützt, two_sum geschützt, quick_two_sum geschützt (|gr| >= |kl|), 0)
// `one` = 1.0 aus einem Speicherpuffer. Der Compiler kennt den Wert nicht. Geschützt wird der
// gemeinsam genutzte Zwischenwert: bb = s·one − a. Dann lassen sich weder (s − bb) noch
// (b − bb) algebraisch vereinfachen.

@group(0) @binding(0) var<storage, read> inp: array<vec2<f32>>;
@group(0) @binding(1) var<storage, read_write> res: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> onebuf: array<f32>;

fn split(a: f32, one: f32) -> vec2<f32> {
    let c = 4097.0 * a;
    let h = c * one - (c - a * one);
    return vec2<f32>(h, a - h * one);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= arrayLength(&inp)) {
        return;
    }
    let one = onebuf[0];
    let a = inp[i].x;
    let b = inp[i].y;
    let p = a * b;
    let e = fma(a, b, -p);
    let sa = split(a, one);
    let sb = split(b, one);
    let ed = ((sa.x * sb.x - p) + sa.x * sb.y + sa.y * sb.x) + sa.y * sb.y;
    let s = a + b;
    let bb = s - a;
    let t = (a - (s - bb)) + (b - bb);
    let bb1 = s * one - a;
    let t1 = (a - (s - bb1)) + (b - bb1);
    let gr = select(a, b, abs(b) > abs(a));
    let kl = select(b, a, abs(b) > abs(a));
    let q1 = kl - (s * one - gr);
    res[2u * i] = vec4<f32>(p, e, ed, s);
    res[2u * i + 1u] = vec4<f32>(t, t1, q1, 0.0);
}
