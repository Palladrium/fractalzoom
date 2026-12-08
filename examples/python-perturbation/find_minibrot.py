"""
find_minibrot.py - Hilfsskript: findet einen Minibrot nahe einem Startpunkt.

Damit wurde die Koordinate des 1e40-Beispielbilds bestimmt (siehe README). Drei Schritte,
alles veröffentlichte Mathematik, in hoher Präzision (gmpy2):

  1. Periode p (Ball-Methode): Die Scheibe |c - C| < r wird von c -> Z_n(c) näherungsweise
     auf eine Scheibe um Z_n mit Radius r * |dZ_n/dc| abgebildet. Enthält diese Scheibe
     die 0, liegt in der Startscheibe ein Kern ("nucleus") der Periode n.
  2. Kern per Newton-Verfahren: löse Z_p(c) = 0, also c := c - Z_p(c) / Z_p'(c).
  3. Größe des Minibrots (Größenschätzung nach C. Heiland-Allen, mathr.co.uk):
     size = 1 / (b * l^2) mit l = prod 2 Z_i und b = 1 + sum 1/l_i  (i = 1..p-1).

Aufruf (im venv, siehe README):
  python find_minibrot.py --re -0.743643887037151 --im 0.131825904205330 --radius 1e-15
"""
import argparse

import gmpy2
from gmpy2 import mpc, mpfr


def ball_period(C, r, maxiter):
    Z, dZ = mpc(0), mpc(0)
    for n in range(1, maxiter + 1):
        dZ = 2 * Z * dZ + 1        # Ableitung dZ/dc
        Z = Z * Z + C
        if abs(Z) < r * abs(dZ):   # Bildscheibe enthält die 0
            return n
        # Großzügiger Fluchtradius: Das Kriterium ist ohnehin eine lineare Näherung und
        # darf auch kurz nach dem Entkommen des Startpunkts noch greifen. Ob wirklich ein
        # Kern existiert, entscheidet danach das Newton-Verfahren.
        if gmpy2.norm(Z) > 1e6:
            return None
    return None


def newton_nucleus(c, p, eps, steps=100):
    for _ in range(steps):
        Z, dZ = mpc(0), mpc(0)
        for _ in range(p):
            dZ = 2 * Z * dZ + 1
            Z = Z * Z + c
        step = Z / dZ
        c = c - step
        if abs(step) < eps:
            return c
    raise SystemExit("Newton konvergiert nicht (Startpunkt zu weit weg, Radius verkleinern)")


def size_estimate(c, p):
    Z, l, b = mpc(0), mpc(1), mpc(1)
    for _ in range(1, p):
        Z = Z * Z + c
        l = 2 * Z * l
        b = b + 1 / l
    return 1 / (b * l * l)  # komplex: Betrag = Größe, Winkel = Drehung des Minibrots


def main():
    ap = argparse.ArgumentParser(description="Minibrot-Kern per Ball-Periode + Newton finden")
    ap.add_argument("--re", required=True)
    ap.add_argument("--im", required=True)
    ap.add_argument("--radius", required=True, help="Suchradius, z. B. 1e-15")
    ap.add_argument("--maxiter", type=int, default=100000)
    a = ap.parse_args()

    # Präzision: Minibrots sind oft viel kleiner als der Suchradius (bis etwa radius^2
    # und kleiner), deshalb großzügig 3x die Bits des Radius plus Reserve.
    bits = 3 * int(-gmpy2.log2(mpfr(a.radius))) + 128
    gmpy2.get_context().precision = bits
    C = mpc(mpfr(a.re), mpfr(a.im))
    r = mpfr(a.radius)

    p = ball_period(C, r, a.maxiter)
    if p is None:
        raise SystemExit("Keine Periode gefunden (Punkt entkommt oder maxiter zu klein)")
    c = newton_nucleus(C, p, eps=r * mpfr(2) ** (-bits // 2))
    s = size_estimate(c, p)
    digits = int(-gmpy2.log10(abs(s))) + 6  # genug Stellen, um den Minibrot aufzulösen
    print(f"Periode:  {p}")
    print(f"Kern re:  {format(c.real, f'.{digits}f')}")
    print(f"Kern im:  {format(c.imag, f'.{digits}f')}")
    print(f"Größe:    {float(abs(s)):.3e}   (Abstand zum Start: {float(abs(c - C)):.3e})")
    # Gemessen: Ein Minibrot ist etwa 2.35 * Größe hoch. Bildhöhe = 4 / zoom (render.py).
    print(f"Zoom, bei dem der Minibrot ca. 1/4 der Bildhöhe füllt: {float(0.4 / abs(s)):.1e}")


if __name__ == "__main__":
    main()
