"""GMP-Messlatte für K1 (nur Vergleichsmessung, nicht Teil des Produkts).

Misst mit gmpy2 (GMP/MPFR) dieselben Größen wie `cargo run --release -- bench`:
- Quadrat und Multiplikation als Festkomma-Operation (mpz: (a*b) >> 64F) und mit MPFR,
- Referenzorbit-Durchsatz (mpz-Festkomma) bei Zoom 1e1000, 1e3000, 1e10000.

Aufruf (aus diesem Ordner):
  ..\\..\\examples\\python-perturbation\\.venv\\Scripts\\python.exe -I bench_gmp.py [--raw] [--quick] [--check]

--raw    nur Zeilen "R <key> <sekunden>" (wird vom Rust-bench eingelesen)
--quick  kürzere Messzeiten
--check  gibt Z_n des Referenzorbits bei 1e1000 aus (Abgleich mit `k1-bignum orbit --zoom 1000`)

Der Python-Overhead pro Ausdruck wird mit 1-Limb-Operanden gemessen und abgezogen.
"""

import math
import random
import sys
import timeit

import gmpy2
from gmpy2 import mpfr, mpz

OP_BITS = [1000, 3300, 10000, 33000, 100000]
ZOOMS = [(1000, "1e1000"), (3000, "1e3000"), (10000, "1e10000")]
CX = "-0.74364388703715077917733712764865123365606512961"
CY = "0.13182590420532975019885386611159802085296335374"

RAW = "--raw" in sys.argv
QUICK = "--quick" in sys.argv
TARGET = 0.06 if QUICK else 0.25


def frac_for_bits(bits):
    return -(-bits // 64)


def frac_for_zoom(z):
    return math.ceil((z * math.log2(10) + 64) / 64)


def best_time(stmt, glb, target=TARGET):
    """Bestwert von 5 Blöcken, Zeit pro Ausführung in Sekunden."""
    t = timeit.Timer(stmt, globals=glb)
    n = 1
    while True:
        el = t.timeit(n)
        if el >= target / 8:
            break
        n = int(n * min(16.0, max(1.5, (target / 8) / max(el, 1e-9) * 1.2))) + 1
    return min(t.repeat(5, n)) / n


def emit(key, secs):
    if RAW:
        print(f"R {key} {secs:e}", flush=True)
    else:
        print(f"{key:40s} {secs * 1e6:12.3f} µs", flush=True)


def parse_fixed(s, frac):
    """Dezimalstring -> mpz-Festkomma mit 64*frac Nachkommabits (abgeschnitten)."""
    q = gmpy2.mpq(s)
    v = abs(q) * (mpz(1) << (64 * frac))
    m = mpz(v.numerator // v.denominator)
    return -m if q < 0 else m


def orbit_py(cx, cy, s, iters):
    x = mpz(0)
    y = mpz(0)
    four = mpz(4) << s
    s1 = s - 1
    for i in range(iters):
        x2 = (x * x) >> s
        y2 = (y * y) >> s
        if x2 + y2 > four:
            return i, x, y
        xy = (x * y) >> s1
        x = x2 - y2 + cx
        y = xy + cy
    return iters, x, y


def main():
    rnd = random.Random(1)
    print(f"# gmpy2 {gmpy2.version()}, {gmpy2.mp_version()}, {gmpy2.mpfr_version()}", flush=True)

    # Python-Overhead pro Ausdruck (1-Limb-Operanden)
    small = {"a": mpz(3), "b": mpz(5), "s": 1}
    ov_mul = best_time("(a*b)>>s", small)
    ov_sqr = best_time("(a*a)>>s", small)
    ov_add = best_time("a+b", small)
    gmpy2.get_context().precision = 64
    fs = {"a": mpfr(3), "b": mpfr(5), "square": gmpy2.square}
    ov_fmul = best_time("a*b", fs)
    ov_fsqr = best_time("square(a)", fs)
    emit("overhead/py", ov_mul)

    for bits in OP_BITS:
        f = frac_for_bits(bits)
        s = 64 * f
        a = mpz(rnd.getrandbits(s + 2))
        b = mpz(rnd.getrandbits(s + 2))
        g = {"a": a, "b": b, "s": s}
        emit(f"op/gmp/sqr/{bits}", max(best_time("(a*a)>>s", g) - ov_sqr, 1e-9))
        emit(f"op/gmp/mul/{bits}", max(best_time("(a*b)>>s", g) - ov_mul, 1e-9))
        gmpy2.get_context().precision = s + 64
        fa = mpfr(a) / (mpz(1) << s)
        fb = mpfr(b) / (mpz(1) << s)
        fg = {"a": fa, "b": fb, "square": gmpy2.square}
        emit(f"op/mpfr/sqr/{bits}", max(best_time("square(a)", fg) - ov_fsqr, 1e-9))
        emit(f"op/mpfr/mul/{bits}", max(best_time("a*b", fg) - ov_fmul, 1e-9))

    for z, zname in ZOOMS:
        f = frac_for_zoom(z)
        s = 64 * f
        cx = parse_fixed(CX, f)
        cy = parse_fixed(CY, f)
        # bring x, y into the "full precision" regime first (all limbs populated)
        _, x, y = orbit_py(cx, cy, s, 50)
        g = {"x": x, "y": y, "s": s, "s1": s - 1, "cx": cx, "cy": cy}
        t_sqr = best_time("(x*x)>>s", g) - ov_sqr
        t_mul = best_time("(x*y)>>s1", g) - ov_mul
        t_add = best_time("x+cx", g) - ov_add
        # one iteration: 2 squares, 1 product, 5 additions/comparisons
        emit(f"orbit/gmp/ops/{zname}", 2 * t_sqr + t_mul + 5 * max(t_add, 0.0))
        # real Python loop (includes interpreter overhead)
        probe_n = 30
        t0 = timeit.default_timer()
        orbit_py(cx, cy, s, probe_n)
        probe = (timeit.default_timer() - t0) / probe_n
        iters = max(50, min(200000, int((0.3 if QUICK else 1.2) / 2 / probe)))
        best = float("inf")
        for _ in range(2):
            t0 = timeit.default_timer()
            n, _, _ = orbit_py(cx, cy, s, iters)
            el = timeit.default_timer() - t0
            assert n == iters, "orbit escaped"
            best = min(best, el / iters)
        emit(f"orbit/gmp/py/{zname}", best)

    if "--check" in sys.argv:
        f = frac_for_zoom(1000)
        s = 64 * f
        cx = parse_fixed(CX, f)
        cy = parse_fixed(CY, f)
        x = mpz(0)
        y = mpz(0)
        for n in range(1, 10001):
            x2 = (x * x) >> s
            y2 = (y * y) >> s
            xy = (x * y) >> (s - 1)
            x = x2 - y2 + cx
            y = xy + cy
            if n in (1, 10, 100, 1000, 10000):
                print(f"Z_{n} = {float(gmpy2.mpq(x, mpz(1) << s)):.17e} + {float(gmpy2.mpq(y, mpz(1) << s)):.17e} i")


if __name__ == "__main__":
    main()
