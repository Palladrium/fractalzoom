"""
minibrot_chain.py - erzeugt die tiefen Testkoordinaten für den K5-Benchmark.

Nutzt die Funktionen aus examples/python-perturbation/find_minibrot.py (Ball-Periode,
Newton auf Z_p(c) = 0, Größenschätzung 1/(b·l²)) und geht schrittweise tiefer:

  Start = Kern + d · exp(i·(arg(size) + theta)),   d = |size|^alpha,  Suchradius d/100

Ab einem Minibrot der Größe s liegt der Startpunkt also in dessen "Dekoration" (eingebettete
Julia-Mengen). Der nächste dort gefundene Minibrot ist deutlich kleiner (empirisch etwa s^1.4
bis s^1.6), die Periode wächst ungefähr additiv. Alles veröffentlichte Mathematik.

Aufruf (aus prototypes/k5-bla, mit dem venv des Python-Beispiels, isoliert):
  ..\\..\\examples\\python-perturbation\\.venv\\Scripts\\python -I tools\\minibrot_chain.py \\
      --re <Kern re> --im <Kern im> --period <p> --steps 3 --alpha 0.7
"""
import argparse
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "examples" / "python-perturbation"))

import gmpy2  # noqa: E402
from gmpy2 import mpc, mpfr  # noqa: E402

from find_minibrot import ball_period, newton_nucleus, size_estimate  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--re", required=True)
    ap.add_argument("--im", required=True)
    ap.add_argument("--period", type=int, required=True)
    ap.add_argument("--steps", type=int, default=1)
    ap.add_argument("--alpha", type=float, nargs="+", default=[0.7],
                    help="Exponent für den Abstand d = |size|^alpha (eine Zahl pro Schritt, "
                         "die letzte gilt für alle weiteren)")
    ap.add_argument("--theta", type=float, default=1.0472, help="Richtung relativ zum Minibrot")
    ap.add_argument("--maxiter", type=int, default=2_000_000)
    a = ap.parse_args()

    # Startpräzision grob, wird pro Schritt neu gesetzt
    gmpy2.get_context().precision = 4 * len(a.re) + 256
    c = mpc(mpfr(a.re), mpfr(a.im))
    p = a.period
    s = size_estimate(c, p)
    for step in range(a.steps):
        alpha = a.alpha[min(step, len(a.alpha) - 1)]
        ls = float(gmpy2.log10(abs(s)))
        d_log10 = alpha * ls
        r_log10 = d_log10 - 2
        bits = 3 * int(-r_log10 * 3.3219281) + 128
        gmpy2.get_context().precision = bits
        c = mpc(c)  # auf neue Präzision heben (Wert exakt)
        d = mpfr(10) ** mpfr(d_log10)
        r = mpfr(10) ** mpfr(r_log10)
        t0 = time.perf_counter()
        # Nicht jede Richtung trifft eine Dekoration mit Kern in der Suchscheibe:
        # dann die Richtung in festen Schritten drehen (dokumentiert in der Ausgabe).
        for k in range(12):
            theta = a.theta + k * 0.5236
            ang = gmpy2.phase(s) + theta
            start = c + d * mpc(gmpy2.cos(ang), gmpy2.sin(ang))
            p_new = ball_period(start, r, a.maxiter)
            if p_new is None:
                print(f"# theta = {theta:.4f}: keine Periode", flush=True)
                continue
            try:
                c_new = newton_nucleus(start, p_new, eps=r * mpfr(2) ** (-bits // 2))
                break
            except SystemExit:
                print(f"# theta = {theta:.4f}: Periode {p_new}, Newton konvergiert nicht", flush=True)
        else:
            raise SystemExit(f"Schritt {step + 1}: keine Periode gefunden")
        print(f"# theta = {theta:.4f}", flush=True)
        c = c_new
        p = p_new
        s = size_estimate(c, p)
        digits = int(-gmpy2.log10(abs(s))) + 8
        print(f"# Schritt {step + 1}: alpha {alpha}, d = 1e{d_log10:.1f}, Radius 1e{r_log10:.1f}, "
              f"{bits} Bit, {time.perf_counter() - t0:.1f} s", flush=True)
        print(f"period={p}")
        print(f"re={format(c.real, f'.{digits}f')}")
        print(f"im={format(c.imag, f'.{digits}f')}")
        print(f"size={format(abs(s), '.3e')}  log10={float(gmpy2.log10(abs(s))):.2f}  "
              f"zoom_quarter={format(0.4 / abs(s), '.2e')}", flush=True)


if __name__ == "__main__":
    main()
