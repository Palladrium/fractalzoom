"""
validate.py - Prüft Perturbation + Rebasing gegen die direkte Rechnung in hoher Präzision.

Für ein kleines Raster (Standard 48x32) wird jedes Pixel dreimal gerechnet:
  A) direkt:  Z_{n+1} = Z_n^2 + c  komplett in gmpy2/MPFR (langsam, aber "die Wahrheit")
  B) Perturbation MIT Rebasing        (render.perturb, wie im Renderer)
  C) Perturbation OHNE Rebasing       (nur zum Vergleich: zeigt die klassischen Glitches)
Verglichen wird die ganzzahlige Iterationszahl, bei der das Pixel entkommt (-1 = innen).

Damit A und B/C exakt dasselbe c rechnen: c = C + dc, wobei C genauso eingelesen wird wie
in der Referenz und dc derselbe double-Wert ist. Die Summe ist in der Präzision von A exakt.

Chaotische Pixel: Ganz nah am Rand eines tiefen Minibrots ändert sich die WAHRE
Iterationszahl schon, wenn man c um 1/10000 Pixel verschiebt. Dort hat das Pixel keinen
eindeutigen Wert, und jede double-Rechnung trifft einen leicht verschobenen Punkt. Solche
Abweichungen sind Rauschen, keine Glitches. Das Skript prüft das für jedes abweichende Pixel.
"""
import argparse
import time
from concurrent.futures import ProcessPoolExecutor

import gmpy2
import numpy as np
from gmpy2 import mpc, mpfr

from render import R2, perturb, pixel_offsets, precision_for_zoom, reference_orbit

SHIFT = 1e-4  # Verschiebung für den Chaos-Test, in Pixeln


def direct_row(args):
    """Eine Liste von Pixeln direkt in hoher Präzision iterieren (läuft in eigenem Prozess)."""
    center_re, center_im, offsets, maxiter, bits = args
    gmpy2.get_context().precision = bits
    C = mpc(mpfr(center_re), mpfr(center_im))   # identisch gerundet wie in reference_orbit()
    gmpy2.get_context().precision = bits + 64   # Reserve: so ist C + dc exakt
    out = []
    for d in offsets:
        c = C + mpc(complex(d))
        Z = mpc(0)
        n_esc = -1
        for n in range(1, maxiter + 1):
            Z = Z * Z + c
            if gmpy2.norm(Z) > R2:
                n_esc = n
                break
        out.append(n_esc)
    return out


def direct(pool, a, bits, offsets):
    """Direkte Rechnung für beliebig viele Pixel, in Paketen auf alle CPU-Kerne verteilt."""
    offsets = np.asarray(offsets).ravel()
    if offsets.size == 0:
        return np.zeros(0, np.int64)
    packets = np.array_split(offsets, max(1, offsets.size // 32))
    jobs = [(a.re, a.im, p, a.maxiter, bits) for p in packets]
    return np.concatenate([np.array(r, np.int64) for r in pool.map(direct_row, jobs)])


def report(name, test, truth, chaotic):
    bad = test != truth
    real = bad & ~chaotic
    print(f"{name:28s} Abweichungen: {bad.sum():4d} von {truth.size}, davon chaotisch: "
          f"{(bad & chaotic).sum():3d}  =>  echte Fehler: {real.sum():4d}"
          f"   (max |Differenz|: {np.abs(test - truth)[bad].max() if bad.any() else 0})")
    return real


def main():
    ap = argparse.ArgumentParser(description="Perturbation+Rebasing gegen direkte Rechnung prüfen")
    # Standardort: Minibrot der Periode 3038 im Seahorse Valley (Größe 1e-28, siehe README).
    # Die Referenz (Bildmitte) liegt absichtlich 3e-28 links NEBEN dem Minibrot: Der
    # Minibrot ist im Bild, die Referenz aber nicht darin. Klassischer Glitch-Fall.
    ap.add_argument("--re", default="-0.7436438870371507791816632192617917")
    ap.add_argument("--im", default="0.1318259042053297501912972631286389")
    ap.add_argument("--zoom", default="1e28")
    ap.add_argument("--width", type=int, default=48)
    ap.add_argument("--height", type=int, default=32)
    ap.add_argument("--maxiter", type=int, default=40000)
    a = ap.parse_args()

    bits = precision_for_zoom(a.zoom)
    dc, spacing = pixel_offsets(a.width, a.height, a.zoom)
    print(f"Ort: {a.re} + {a.im} i, Zoom {a.zoom}, {a.width}x{a.height} Pixel, "
          f"maxiter {a.maxiter}, Referenz {bits} Bit")

    t0 = time.perf_counter()
    orbit = reference_orbit(a.re, a.im, a.maxiter, bits)
    with_rb = perturb(orbit, dc, a.maxiter, rebase=True)["iter"]
    without_rb = perturb(orbit, dc, a.maxiter, rebase=False)["iter"]
    t1 = time.perf_counter()
    print(f"Perturbation (beide Varianten): {t1 - t0:.2f} s")

    with ProcessPoolExecutor() as pool:
        truth = direct(pool, a, bits, dc).reshape(dc.shape)
        t2 = time.perf_counter()
        print(f"Direkte Rechnung ({bits + 64} Bit): {t2 - t1:.2f} s")

        # Chaos-Test nur für Pixel, die in B oder C abweichen: c um +-SHIFT Pixel verschieben.
        suspect = (with_rb != truth) | (without_rb != truth)
        plus = direct(pool, a, bits, dc[suspect] + SHIFT * spacing)
        minus = direct(pool, a, bits, dc[suspect] - SHIFT * spacing)
        chaotic = np.zeros(dc.shape, bool)
        chaotic[suspect] = (plus != truth[suspect]) | (minus != truth[suspect])
        print(f"Chaos-Test (+-{SHIFT} Pixel) für {suspect.sum()} Pixel: "
              f"{time.perf_counter() - t2:.2f} s")

    esc = truth[truth >= 0]
    print(f"Iterationen (direkt): min {esc.min() if esc.size else '-'}, "
          f"max {esc.max() if esc.size else '-'}, innen: {(truth < 0).sum()} Pixel\n")
    report("Perturbation MIT Rebasing:", with_rb, truth, chaotic)
    real = report("Perturbation OHNE Rebasing:", without_rb, truth, chaotic)

    if real.any():
        print("\nGlitch-Karte ohne Rebasing (X = echter Fehler, c = nur chaotisch):")
        for y in range(dc.shape[0]):
            print("  " + "".join("X" if real[y, x] else "c" if chaotic[y, x] else "."
                                 for x in range(dc.shape[1])))


if __name__ == "__main__":
    main()
