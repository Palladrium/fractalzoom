"""Mandelbulb: ein 3D-Fraktal per Raymarching (Distance Estimation), reines numpy.

Prinzip: Für jeden Bildpunkt wird ein Sehstrahl in die Szene geschickt. Eine
Abstandsfunktion (Distance Estimator) sagt an jedem Punkt, wie weit das Fraktal
mindestens entfernt ist. Der Strahl springt genau so weit vor, bis er die
Oberfläche trifft ("sphere tracing"). Dann wird beleuchtet.

Aufruf:  ..\\python-perturbation\\.venv\\Scripts\\python mandelbulb.py
Ausgabe: output/mandelbulb.png
"""
import os
import numpy as np
from PIL import Image, ImageDraw, ImageFont

POWER = 8
ITER = 10
W, H = 640, 480

def de(p):
    """Abstandsschätzung zum Mandelbulb für Punkte p (N,3). Liefert (Abstand, Orbit-Trap)."""
    z = p.copy()
    dr = np.ones(len(p))
    r = np.linalg.norm(z, axis=1)
    trap = np.full(len(p), 1e9)
    alive = np.ones(len(p), bool)
    for _ in range(ITER):
        r = np.linalg.norm(z, axis=1)
        alive &= r < 2.0
        if not alive.any():
            break
        a = alive
        ra = np.maximum(r[a], 1e-12)
        theta = np.arccos(np.clip(z[a, 2] / ra, -1, 1)) * POWER    # Kugelkoordinaten:
        phi = np.arctan2(z[a, 1], z[a, 0]) * POWER                  # Winkel ver-n-fachen,
        dr[a] = ra ** (POWER - 1) * POWER * dr[a] + 1.0             # Radius hoch n
        zr = ra ** POWER
        z[a] = zr[:, None] * np.stack([np.sin(theta) * np.cos(phi),
                                       np.sin(theta) * np.sin(phi),
                                       np.cos(theta)], axis=1) + p[a]
        trap[a] = np.minimum(trap[a], ra)
    r = np.maximum(np.linalg.norm(z, axis=1), 1e-12)
    return 0.5 * np.log(r) * r / dr, trap

def render(cam, target, fov, out_name, label):
    fwd = target - cam; fwd /= np.linalg.norm(fwd)
    right = np.cross(fwd, [0, 0, 1.0]); right /= np.linalg.norm(right)
    up = np.cross(right, fwd)
    u = (np.arange(W) - W / 2 + 0.5) / H
    v = -(np.arange(H) - H / 2 + 0.5) / H
    uu, vv = np.meshgrid(u, v)
    dirs = fwd + np.tan(fov / 2) * 2 * (uu[..., None] * right + vv[..., None] * up)
    dirs = (dirs / np.linalg.norm(dirs, axis=-1, keepdims=True)).reshape(-1, 3)
    n = len(dirs)
    t = np.zeros(n); steps = np.zeros(n); hit = np.zeros(n, bool); trap = np.zeros(n)
    active = np.ones(n, bool)
    pix = 1.0 / H * np.tan(fov / 2) * 2               # Winkelgröße eines Pixels
    for i in range(220):                                # Sphere Tracing
        idx = np.flatnonzero(active)
        if len(idx) == 0:
            break
        p = cam + dirs[idx] * t[idx, None]
        d, tr = de(p)
        t[idx] += d * 0.9
        steps[idx] += 1
        h = d < pix * t[idx] * 0.5                      # Treffer: Abstand kleiner als ein halbes Pixel
        hit[idx[h]] = True; trap[idx[h]] = tr[h]
        active[idx[h | (t[idx] > 6.0)]] = False
    # Beleuchtung
    img = np.zeros((n, 3))
    bg = (1 - (np.arange(n) // W) / H)[:, None]
    img[:] = np.array([0.02, 0.03, 0.08]) + bg * np.array([0.10, 0.12, 0.22])
    hi = np.flatnonzero(hit)
    p = cam + dirs[hi] * t[hi, None]
    eps = np.maximum(pix * t[hi] * 0.5, 1e-5)[:, None]
    nrm = np.zeros((len(hi), 3))
    for k in range(3):                                  # Normale aus dem Gradienten der Abstandsfunktion
        e = np.zeros(3); e[k] = 1
        nrm[:, k] = de(p + e * eps)[0] - de(p - e * eps)[0]
    nrm /= np.linalg.norm(nrm, axis=1, keepdims=True) + 1e-12
    light = np.array([0.6, -0.5, 0.8]); light /= np.linalg.norm(light)
    diff = np.clip(nrm @ light, 0, 1)
    half = light - dirs[hi]; half /= np.linalg.norm(half, axis=1, keepdims=True)
    spec = np.clip(np.sum(nrm * half, axis=1), 0, 1) ** 40
    ao = np.clip(1.0 - steps[hi] / 120.0, 0.15, 1.0)    # Schritte als billige Umgebungsverdeckung
    tt = np.clip(trap[hi], 0, 1)                         # Färbung über Orbit-Trap
    base = np.stack([0.9 - 0.5 * tt, 0.55 + 0.1 * tt, 0.25 + 0.6 * tt], axis=1)
    col = base * (0.18 + 0.82 * diff[:, None]) * ao[:, None] + 0.35 * spec[:, None]
    img[hi] = col
    img = np.clip(img, 0, 1) ** (1 / 1.6)
    out = Image.fromarray((img.reshape(H, W, 3) * 255).astype(np.uint8))
    d = ImageDraw.Draw(out)
    try:
        font = ImageFont.truetype("arial.ttf", 18)
    except OSError:
        font = ImageFont.load_default()
    d.text((10, 8), label, fill=(235, 235, 235), font=font)
    return out

def main():
    out_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "output")
    os.makedirs(out_dir, exist_ok=True)
    a = render(np.array([2.9, -2.0, 1.6]), np.array([0, 0, -0.05]), np.radians(40),
               "a", "Mandelbulb (Potenz 8): Gesamtansicht")
    print("Gesamtansicht fertig")
    b = render(np.array([0.95, -0.55, 0.62]), np.array([0.55, -0.25, 0.35]), np.radians(28),
               "b", "Mandelbulb: Nahaufnahme der Oberfläche")
    print("Nahaufnahme fertig")
    sheet = Image.new("RGB", (2 * W, H))
    sheet.paste(a, (0, 0)); sheet.paste(b, (W, 0))
    path = os.path.join(out_dir, "mandelbulb.png")
    sheet.save(path)
    print("gespeichert:", path)

if __name__ == "__main__":
    main()
