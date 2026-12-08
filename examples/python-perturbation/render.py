"""
render.py - Deep-Zoom-Mandelbrot mit Perturbation und Rebasing (Lehrbeispiel).

Idee in drei Sätzen:
  1. Nur EIN Punkt (die Bildmitte C) wird in hoher Präzision iteriert: der Referenzorbit Z_n.
  2. Jedes Pixel rechnet nur seine kleine Abweichung z_n von diesem Orbit, in normalem
     complex128 (double), vektorisiert mit numpy über alle Pixel gleichzeitig.
  3. Rebasing (Zhuoran, 2021): Kommt das Pixel näher an 0 als an die Referenz, wechselt es
     auf den Anfang des Referenzorbits. Damit reicht eine einzige Referenz, ohne Glitches.

Beispiel (im venv, siehe README):
  python render.py --re -0.743643887037151 --im 0.131825904205330 --zoom 1e12 --maxiter 5000 --de
"""
import argparse
import time
from pathlib import Path

import gmpy2
import numpy as np
from gmpy2 import mpc, mpfr
from PIL import Image

# Fluchtradius. Größer als das mathematisch nötige 2, damit die geglättete
# Iterationszahl und die Distanzschätzung (DE) genauer werden.
ESCAPE_RADIUS = 1000.0
R2 = ESCAPE_RADIUS ** 2
LOG_R = np.log(ESCAPE_RADIUS)


# ---------------------------------------------------------------------------
# 1. Präzision und Pixelraster
# ---------------------------------------------------------------------------
def precision_for_zoom(zoom: str) -> int:
    """Bits für die Referenz: log2(zoom) für die Tiefe plus 64 Bit Reserve.

    Bei Zoom 1e50 sind das ca. 166 + 64 = 230 Bit. Die Pixel selbst brauchen das nicht,
    nur der eine Referenzpunkt.
    """
    return int(gmpy2.log2(mpfr(zoom))) + 64


def pixel_offsets(width: int, height: int, zoom: str):
    """Abweichung c jedes Pixels von der Bildmitte (complex128) und der Pixelabstand.

    Die Bildhöhe überdeckt 4/zoom in der komplexen Ebene (zoom 1 = ganzes Apfelmännchen).
    Wichtig: Diese Abweichungen sind KLEIN (z. B. 1e-50) und deshalb in double exakt
    genug darstellbar. Der große Teil (die Mitte, z. B. -0.7436...) steckt nur in der Referenz.
    """
    spacing = float(4 / (mpfr(zoom) * height))
    if spacing < 1e-290:
        raise SystemExit("Pixelabstand < 1e-290: complex128 läuft hier aus dem Exponentenbereich. "
                         "Dafür braucht man einen floatexp-Typ (siehe README).")
    x = (np.arange(width) - (width - 1) / 2) * spacing
    y = ((height - 1) / 2 - np.arange(height)) * spacing  # Zeile 0 = oben = großer Imaginärteil
    return x[None, :] + 1j * y[:, None], spacing


# ---------------------------------------------------------------------------
# 2. Referenzorbit in hoher Präzision:  Z_{n+1} = Z_n^2 + C
# ---------------------------------------------------------------------------
def reference_orbit(center_re: str, center_im: str, maxiter: int, bits: int) -> np.ndarray:
    """Iteriert die Bildmitte C mit 'bits' Bit Präzision (gmpy2/MPFR).

    Gerechnet wird exakt (bis auf 'bits'), gespeichert wird aber nur complex128:
    Die Werte Z_n liegen alle in |Z| <= 1000, dafür reichen 53 Bit Mantisse völlig.
    Die Präzision wird nur gebraucht, damit der ORBIT stimmt (Chaos verstärkt jeden
    Rundungsfehler), nicht für die Speicherung.
    Rückgabe: Z_0 = 0, Z_1 = C, ... bis maxiter oder bis die Referenz selbst entkommt.
    """
    gmpy2.get_context().precision = bits
    C = mpc(mpfr(center_re), mpfr(center_im))
    Z = mpc(0)
    orbit = [0j]
    for _ in range(maxiter):
        Z = Z * Z + C
        orbit.append(complex(Z))
        if gmpy2.norm(Z) > R2:  # Referenz entkommt: Orbit endet hier (Pixel rebasen dann)
            break
    return np.array(orbit, dtype=np.complex128)


# ---------------------------------------------------------------------------
# 3. Perturbation + Rebasing, vektorisiert über alle Pixel
# ---------------------------------------------------------------------------
# Pixel pro Block. Kleine Arrays bleiben im CPU-Cache: gemessen ca. 6x schneller, als alle
# 360.000 Pixel eines 800x450-Bilds auf einmal durch numpy zu schicken.
CHUNK = 32768


def perturb(orbit: np.ndarray, dc: np.ndarray, maxiter: int,
            rebase: bool = True, derivative: bool = False) -> dict:
    """Zerlegt das Bild in Blöcke zu CHUNK Pixeln und rechnet jeden mit perturb_block()."""
    flat = dc.ravel()
    parts = [perturb_block(orbit, flat[i:i + CHUNK], maxiter, rebase, derivative)
             for i in range(0, flat.size, CHUNK)]
    out = {k: np.concatenate([p[k] for p in parts]).reshape(dc.shape)
           for k in ("iter", "smooth", "de")}
    out["rebases"] = sum(p["rebases"] for p in parts)
    return out


def perturb_block(orbit: np.ndarray, dc: np.ndarray, maxiter: int,
                  rebase: bool, derivative: bool) -> dict:
    """Rechnet alle Pixel eines Blocks gleichzeitig (dc ist hier ein 1D-Array).

    Herleitung: Das Pixel hat den vollen Wert X_n = Z_m + z_n (Referenz + Abweichung)
    und das volle c = C + dc. Einsetzen in X_{n+1} = X_n^2 + C + dc und Abziehen von
    Z_{m+1} = Z_m^2 + C ergibt die Perturbationsformel
                    z_{n+1} = 2 Z_m z_n + z_n^2 + dc = (2 Z_m + z_n) z_n + dc .
    Darin kommt C nicht mehr vor, nur kleine Zahlen: double genügt.

    Rebasing: Ist |X| < |z|, liegt das Pixel näher an 0 als an der Referenz. Dann ist
    X = Z_m + z die Differenz zweier fast gleich großer Zahlen (Auslöschung), X verliert
    relative Genauigkeit, und genau von diesem kleinen X hängt der weitere Orbit ab. Das
    ist die Ursache klassischer "Glitches". Lösung: z := X und m := 0. Weil Z_0 = 0,
    bleibt X unverändert, aber das Pixel folgt jetzt dem Referenzorbit von vorn, und es
    gilt wieder |z| <= |X|. Jedes Pixel hat deshalb seinen eigenen Referenzindex m
    (Array), unabhängig von der globalen Iterationszahl n.
    Dasselbe passiert, wenn m das Ende des Referenzorbits erreicht (Referenz entkommen).

    rebase=False schaltet nur das |X| < |z|-Kriterium ab (für validate.py: zeigt Glitches).
    derivative=True rechnet zusätzlich dX/dc für die Distanzschätzung mit.
    """
    n_pix = dc.size
    M = len(orbit) - 1                   # letzter Index im Referenzorbit

    # Zustand nur der noch aktiven Pixel. 'idx' merkt sich die Pixelnummer.
    idx = np.arange(n_pix)
    c = dc.astype(np.complex128)
    z = np.zeros(n_pix, np.complex128)   # Abweichung z_n
    m = np.zeros(n_pix, np.int64)        # Referenzindex m je Pixel
    Zm = np.zeros(n_pix, np.complex128)  # orbit[m], zwischengespeichert
    X = np.zeros(n_pix, np.complex128)   # voller Wert X = Z_m + z
    dX = np.zeros(n_pix, np.complex128)  # Ableitung dX/dc (nur bei derivative=True)

    iters = np.full(n_pix, -1, np.int64)  # -1 = nicht entkommen ("innen")
    smooth = np.full(n_pix, np.nan)
    de = np.full(n_pix, np.nan)           # Distanzschätzung in Einheiten der Ebene
    rebases = 0

    for n in range(1, maxiter + 1):
        if derivative:
            # Ableitung nach c: dX_{n+1} = 2 X_n dX_n + 1. Sie braucht keine Perturbation:
            # dX wächst stark und hat keine Auslöschung, double mit dem vollen X genügt.
            dX = 2 * X * dX + 1

        # Der Kern: z_{n+1} = (2 Z_m + z_n) z_n + dc, danach einen Schritt in der Referenz weiter.
        z = (2 * Zm + z) * z + c
        m += 1
        Zm = orbit[m]
        X = Zm + z
        X2 = X.real ** 2 + X.imag ** 2

        # Entkommen? Dann Ergebnis speichern und Pixel aus den aktiven Arrays entfernen.
        esc = X2 > R2
        if esc.any():
            j = idx[esc]
            absX = np.sqrt(X2[esc])
            iters[j] = n
            # Geglättete Iterationszahl: stetiger Übergang zwischen n und n+1,
            # abgeleitet aus |X| ~ R^(2^t)  =>  t = log2(ln|X| / ln R).
            smooth[j] = n + 1 - np.log2(np.log(absX) / LOG_R)
            if derivative:
                # Distanzschätzung (Milnor/Thurston): d ~ |X| ln|X| / |dX/dc|
                de[j] = absX * np.log(absX) / np.abs(dX[esc])
            keep = ~esc
            idx, c, z, m, Zm, X, X2, dX = (a[keep] for a in (idx, c, z, m, Zm, X, X2, dX))
            if idx.size == 0:
                break

        # Rebasing: Pixel näher an 0 als an der Referenz, oder Referenzorbit zu Ende.
        reb = m == M
        if rebase:
            reb |= X2 < z.real ** 2 + z.imag ** 2
        if reb.any():
            z[reb] = X[reb]   # z := Z_m + z  (voller Wert wird neue Abweichung)
            m[reb] = 0        # m := 0, und Z_0 = 0
            Zm[reb] = 0
            rebases += int(reb.sum())

    return {"iter": iters, "smooth": smooth, "de": de, "rebases": rebases}


# ---------------------------------------------------------------------------
# 4. Färbung: geglättete Iterationszahl -> Palette, optional DE-Schattierung
# ---------------------------------------------------------------------------
# Stützfarben einer zyklischen Palette (dunkelblau -> hellblau -> weiß -> orange -> schwarz)
PALETTE = np.array([[0, 7, 100], [32, 107, 203], [237, 255, 255],
                    [255, 170, 0], [0, 2, 0]], dtype=np.float64) / 255


def palette_lookup(t: np.ndarray) -> np.ndarray:
    """Zyklische lineare Interpolation zwischen den Stützfarben, t in [0,1) = ein Umlauf."""
    k = len(PALETTE)
    pos = (t % 1.0) * k
    i = np.floor(pos).astype(int) % k
    f = (pos - np.floor(pos))[..., None]
    return PALETTE[i] * (1 - f) + PALETTE[(i + 1) % k] * f


def colorize(result: dict, spacing: float, density: float) -> np.ndarray:
    smooth, de = result["smooth"], result["de"]
    inside = np.isnan(smooth)
    rgb = np.zeros(smooth.shape + (3,))
    if inside.all():
        return (rgb * 255).astype(np.uint8)
    mu = smooth[~inside]
    # Logarithmisch: Am Rand der Menge wachsen die Iterationszahlen explosionsartig,
    # ln() verteilt die Farben gleichmäßiger. Der Minimalwert wird abgezogen, damit
    # das Bild bei jeder Zoomtiefe gleich aussieht (dort sind alle n groß).
    t = np.log1p(mu - mu.min()) * density
    color = palette_lookup(t)
    if not np.isnan(de).all():
        # DE in Pixeln: Pixel, die weniger als ca. 2 Pixel vom Rand entfernt sind, abdunkeln.
        # Das macht feine Filamente sichtbar, die die Iterationszahl allein verschluckt.
        # Achtung: Nahe tiefer Minibrots liegt fast überall ein Filament < 0.01 Pixel
        # entfernt. Dann wird das ganze Bild dunkel (die DE ist korrekt, nicht das Problem).
        d_px = de[~inside] / spacing
        color *= np.clip(d_px / 2.0, 0.0, 1.0)[:, None] ** 0.5
    rgb[~inside] = color
    return (np.clip(rgb, 0, 1) * 255).astype(np.uint8)


# ---------------------------------------------------------------------------
# 5. Kommandozeile
# ---------------------------------------------------------------------------
def main():
    ap = argparse.ArgumentParser(description="Deep-Zoom-Mandelbrot: Perturbation + Rebasing")
    ap.add_argument("--re", default="-0.75", help="Realteil der Bildmitte (String, beliebig genau)")
    ap.add_argument("--im", default="0", help="Imaginärteil der Bildmitte (String)")
    ap.add_argument("--zoom", default="1", help="Zoomfaktor als String, z. B. 1e50")
    ap.add_argument("--width", type=int, default=800)
    ap.add_argument("--height", type=int, default=450)
    ap.add_argument("--maxiter", type=int, default=5000)
    ap.add_argument("--density", type=float, default=0.6,
                    help="Farbzyklen pro e-Faktor der Iterationszahl")
    ap.add_argument("--de", action="store_true", help="Ränder per Distanzschätzung abdunkeln")
    ap.add_argument("--no-rebase", action="store_true", help="Rebasing aus (zeigt Glitches)")
    ap.add_argument("--out", default="output/mandelbrot.png")
    a = ap.parse_args()

    bits = precision_for_zoom(a.zoom)
    dc, spacing = pixel_offsets(a.width, a.height, a.zoom)
    print(f"Präzision Referenz: {bits} Bit, Pixelabstand: {spacing:.3e}")

    t0 = time.perf_counter()
    orbit = reference_orbit(a.re, a.im, a.maxiter, bits)
    t1 = time.perf_counter()
    ref_state = "entkommt" if len(orbit) - 1 < a.maxiter else "bleibt beschränkt"
    print(f"Referenzorbit: {len(orbit) - 1} Iterationen ({ref_state}), {t1 - t0:.2f} s")

    res = perturb(orbit, dc, a.maxiter, rebase=not a.no_rebase, derivative=a.de)
    t2 = time.perf_counter()
    escaped = res["iter"][res["iter"] >= 0]
    total = int(escaped.sum()) + int((res["iter"] < 0).sum()) * a.maxiter
    print(f"Pixel: {t2 - t1:.2f} s, Rebasings: {res['rebases']}, "
          f"innen: {np.mean(res['iter'] < 0):.1%}, "
          f"Iterationen min/max: {escaped.min() if escaped.size else '-'}"
          f"/{escaped.max() if escaped.size else '-'}")
    print(f"Pixel-Iterationen: {total / 1e6:.0f} Mio., {total / (t2 - t1) / 1e6:.0f} Mio. pro Sekunde")

    Path(a.out).parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(colorize(res, spacing, a.density)).save(a.out)
    print(f"Gespeichert: {a.out}  (gesamt {time.perf_counter() - t0:.2f} s)")


if __name__ == "__main__":
    main()
