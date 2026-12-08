"""Galerie: zwölf Fraktalarten im Überblick (flache Zooms, einfache double-Rechnung).

Zeigt, wie unterschiedlich Fraktale aussehen, die alle nach demselben Grundprinzip
entstehen: eine Formel immer wieder anwenden und beobachten, was mit dem Wert passiert.

Aufruf:  ..\\python-perturbation\\.venv\\Scripts\\python galerie.py
Ausgabe: output/galerie.png
"""
import os
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 360, 270          # Größe einer Kachel
MAXIT = 400

def grid(cx, cy, width, flip_y=False):
    """Komplexe Ebene um (cx, cy) mit gegebener Breite als Pixelraster."""
    h = width * H / W
    x = np.linspace(cx - width / 2, cx + width / 2, W)
    y = np.linspace(cy + h / 2, cy - h / 2, H)
    if flip_y:
        y = -y
    return x[None, :] + 1j * y[:, None]

def palette(t):
    """Weiche zyklische Farbpalette (Kosinus-Palette) für Werte t."""
    a = np.array([0.5, 0.5, 0.5]); b = np.array([0.5, 0.5, 0.5])
    c = np.array([1.0, 1.0, 1.0]); d = np.array([0.0, 0.15, 0.30])
    return a + b * np.cos(2 * np.pi * (c * t[..., None] + d))

def escape(step, z0, c, degree=2.0, bailout=1e6, maxit=MAXIT):
    """Generischer Escape-Time-Löser: step(z, c) -> neues z. Liefert glatte Iterationszahl."""
    z = z0.astype(np.complex128).copy()
    c = np.broadcast_to(c, z.shape).astype(np.complex128)
    nu = np.full(z.shape, np.nan)
    alive = np.ones(z.shape, bool)
    for n in range(maxit):
        z[alive] = step(z[alive], c[alive])
        r = np.abs(z)
        esc = alive & (r > bailout)
        nu[esc] = n + 1 - np.log(np.log(r[esc])) / np.log(degree)
        alive &= ~esc
    return nu

def colour_escape(nu, scale=0.03, offset=0.0):
    rgb = palette(np.nan_to_num(nu) * scale + offset)
    rgb[np.isnan(nu)] = 0.0                    # Inneres schwarz
    return rgb

# ---------------------------------------------------------------- Formeln
def mandel(z, c):   return z * z + c
def multi3(z, c):   return z * z * z + c
def multi5(z, c):   return z ** 5 + c
def tricorn(z, c):  return np.conj(z) ** 2 + c
def ship(z, c):     # Burning Ship: vor dem Quadrieren Betrag von Real- und Imaginärteil
    w = np.abs(z.real) + 1j * np.abs(z.imag)
    return w * w + c
def celtic(z, c):   # Celtic: Betrag nur auf den Realteil von z²
    w = z * z
    return np.abs(w.real) + 1j * w.imag + c

def tile_hybrid():
    """Hybrid: abwechselnd eine Mandelbrot- und eine Burning-Ship-Iteration."""
    c = grid(-0.45, 0.0, 3.2)
    z = np.zeros_like(c); nu = np.full(c.shape, np.nan); alive = np.ones(c.shape, bool)
    for n in range(MAXIT):
        f = mandel if n % 2 == 0 else ship
        z[alive] = f(z[alive], c[alive])
        r = np.abs(z); esc = alive & (r > 1e6)
        nu[esc] = n + 1 - np.log(np.log(r[esc])) / np.log(2); alive &= ~esc
    return colour_escape(nu, 0.05)

def tile_julia():
    """Julia-Menge: c fest, der Startwert z ist die Pixelkoordinate."""
    z0 = grid(0.0, 0.0, 3.2)
    return colour_escape(escape(mandel, z0, -0.8 + 0.156j), 0.025, 0.4)

def tile_newton():
    """Newton-Fraktal für z³ = 1: Farbe = zu welcher der drei Wurzeln der Punkt konvergiert."""
    z = grid(0.0, 0.0, 3.0)
    roots = np.exp(2j * np.pi * np.arange(3) / 3)
    n_conv = np.full(z.shape, MAXIT, float)
    for n in range(60):
        z = z - (z ** 3 - 1) / (3 * z ** 2 + 1e-300)
        done = (np.min(np.abs(z[..., None] - roots), axis=-1) < 1e-6) & (n_conv == MAXIT)
        n_conv[done] = n
    idx = np.argmin(np.abs(z[..., None] - roots), axis=-1)
    base = np.array([[0.90, 0.35, 0.25], [0.25, 0.70, 0.45], [0.25, 0.45, 0.90]])[idx]
    shade = np.clip(1.15 - n_conv / 30.0, 0.15, 1.0)[..., None]
    return base * shade

def tile_nova():
    """Nova (Mandelbrot-Ebene): Newton-Schritt für z³-1 plus c, Start bei z=1."""
    c = grid(-0.35, 0.0, 1.6)
    z = np.ones_like(c); n_conv = np.full(c.shape, np.nan); alive = np.ones(c.shape, bool)
    for n in range(MAXIT):
        zn = z[alive] - (z[alive] ** 3 - 1) / (3 * z[alive] ** 2 + 1e-300) + c[alive]
        conv = np.abs(zn - z[alive]) < 1e-8
        z[alive] = zn
        idx = np.flatnonzero(alive)[conv]
        n_conv.flat[idx] = n
        alive.flat[idx] = False
    rgb = palette(np.nan_to_num(n_conv) * 0.05 + 0.15)
    rgb[np.isnan(n_conv)] = 0.0
    return rgb

def tile_lyapunov():
    """Lyapunov-Fraktal (Folge AB): logistische Abbildung mit abwechselnden Raten a, b."""
    a = np.linspace(2.0, 4.0, W)[None, :].repeat(H, 0)
    b = np.linspace(4.0, 2.0, H)[:, None].repeat(W, 1)
    x = np.full(a.shape, 0.5); lam = np.zeros(a.shape)
    seq = "AB"; N = 300
    for n in range(N + 50):
        r = a if seq[n % 2] == "A" else b
        x = r * x * (1 - x)
        if n >= 50:
            lam += np.log(np.abs(r * (1 - 2 * x)) + 1e-300)
    lam /= N
    rgb = np.zeros(a.shape + (3,))
    neg = lam < 0
    t = np.clip(-lam[neg] / 1.5, 0, 1)[:, None]
    rgb[neg] = (1 - t) * np.array([0.25, 0.15, 0.0]) + t * np.array([1.0, 0.85, 0.2])
    rgb[~neg] = np.array([0.02, 0.05, 0.18]) + np.clip(lam[~neg], 0, 1)[:, None] * np.array([0.1, 0.3, 0.7])
    return rgb

TILES = [
    ("Mandelbrot  z²+c",               lambda: colour_escape(escape(mandel,  0 * grid(-0.6, 0, 3.4), grid(-0.6, 0, 3.4)), 0.03)),
    ("Multibrot  z³+c",                lambda: colour_escape(escape(multi3,  0 * grid(0, 0, 3.0), grid(0, 0, 3.0), 3), 0.03, 0.2)),
    ("Multibrot  z⁵+c",                lambda: colour_escape(escape(multi5,  0 * grid(0, 0, 2.8), grid(0, 0, 2.8), 5), 0.04, 0.5)),
    ("Tricorn  conj(z)²+c",            lambda: colour_escape(escape(tricorn, 0 * grid(-0.3, 0, 3.6), grid(-0.3, 0, 3.6)), 0.03, 0.7)),
    ("Burning Ship  (|x|+i|y|)²+c",    lambda: colour_escape(escape(ship,    0 * grid(-0.45, -0.5, 3.4), grid(-0.45, -0.5, 3.4)), 0.03, 0.1)),
    ("Burning Ship: das 'Schiff'",     lambda: colour_escape(escape(ship,    0 * grid(-1.762, 0.028, 0.09, True), grid(-1.762, 0.028, 0.09, True)), 0.02, 0.1)),
    ("Celtic  |Re z²| + i·Im z² + c",  lambda: colour_escape(escape(celtic,  0 * grid(-0.4, 0, 3.6), grid(-0.4, 0, 3.6)), 0.03, 0.3)),
    ("Hybrid  Mandelbrot/Ship",        tile_hybrid),
    ("Julia  c = -0.8+0.156i",         tile_julia),
    ("Newton  z³ = 1",                 tile_newton),
    ("Nova  (Newton + c)",             tile_nova),
    ("Lyapunov  Folge AB",             tile_lyapunov),
]

def main():
    out_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "output")
    os.makedirs(out_dir, exist_ok=True)
    cols, rows, label_h = 4, 3, 26
    sheet = Image.new("RGB", (cols * W, rows * (H + label_h)), (18, 18, 22))
    draw = ImageDraw.Draw(sheet)
    try:
        font = ImageFont.truetype("arial.ttf", 16)
    except OSError:
        font = ImageFont.load_default()
    for i, (name, fn) in enumerate(TILES):
        rgb = np.clip(fn(), 0, 1)
        img = Image.fromarray((rgb * 255).astype(np.uint8))
        x, y = (i % cols) * W, (i // cols) * (H + label_h)
        sheet.paste(img, (x, y + label_h))
        draw.text((x + 8, y + 4), f"{i + 1}. {name}", fill=(235, 235, 235), font=font)
        print(f"{i + 1:2d}/{len(TILES)} {name}")
    path = os.path.join(out_dir, "galerie.png")
    sheet.save(path)
    print("gespeichert:", path)

if __name__ == "__main__":
    main()
