#!/usr/bin/env python3
"""Kalem's mark (2026-10-28; ARCHITECTURE §14 #36): a written K whose leg runs on into the gold full stop.

Drawn with a simulated broad-nib pen: a flat nib (width W, held at 30 degrees) swept along cubic centre lines. Each
step is the quad the nib covers between two samples; all quads go in one path with one orientation, so the nonzero
fill is their union (no seams). Three masters, as icon sets do: large (48 px and up), small (24-32 px: a wider nib, a
bigger dot) and tiny (16 px: no lead-in or hook, a heavy nib, the letter filling more of the tile). Plus one-colour
versions of the large one.

    python3 design/logo/kalem_mark.py     # writes the SVGs beside this file

A hand-drawn redraw (a letterer) is due before 1.0; this is the alpha's mark and the shape to redraw from.
"""
import math
import os

INK, GOLD, TILE = '#e9e3d6', '#e8aa5c', '#151310'
ANGLE = 30
DOT = (816, 734)

STEM = [((404, 258), (424, 228), (450, 210), (478, 206)),
        ((478, 206), (462, 420), (430, 620), (398, 790)),
        ((398, 790), (388, 846), (342, 868), (310, 842))]
ARM = [((770, 220), (748, 236), (646, 326), (450, 512))]
LEG = [((440, 516), (512, 540), (560, 640), (598, 726)),
       ((598, 726), (628, 800), (716, 820), (790, 754))]
TINY = [[((476, 206), (462, 420), (434, 640), (406, 812))],
        [((780, 222), (704, 296), (590, 404), (470, 506))],
        [((452, 520), (530, 548), (580, 648), (612, 738)), ((612, 738), (638, 800), (704, 816), (770, 776))]]

def cubic(p0, p1, p2, p3, t):
    u = 1 - t
    return tuple(u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d for a, b, c, d in zip(p0, p1, p2, p3))

def sweep(segs, w, n):
    pts = []
    for s in segs:
        for i in range(n + 1):
            if pts and i == 0:
                continue
            pts.append(cubic(*s, i / n))
    nx, ny = math.cos(math.radians(ANGLE)) * w / 2, -math.sin(math.radians(ANGLE)) * w / 2
    out = []
    for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
        q = [(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)]
        area = sum(q[i][0] * q[(i + 1) % 4][1] - q[(i + 1) % 4][0] * q[i][1] for i in range(4))
        if abs(area) < 1e-6:
            continue
        if area < 0:
            q = q[::-1]
        out.append('M' + ' L'.join(f'{x:.0f} {y:.0f}' for x, y in q) + ' Z')
    return ''.join(out)

def build(strokes, w, n, dot_r, fill):
    """The ink centred optically (its box, the nib's reach and the dot, centred 20 units above the middle) and scaled
    so the box is at most `fill` of the tile."""
    allp = [cubic(*s, i / 40) for st in strokes for s in st for i in range(41)]
    allp += [(DOT[0] + dot_r, DOT[1]), (DOT[0], DOT[1] + dot_r)]
    nx, ny = math.cos(math.radians(ANGLE)) * w / 2, math.sin(math.radians(ANGLE)) * w / 2
    xs, ys = [p[0] for p in allp], [p[1] for p in allp]
    x0, x1, y0, y1 = min(xs) - nx, max(xs) + nx, min(ys) - ny, max(ys) + ny
    k = min(1.0, fill * 1024 / max(x1 - x0, y1 - y0))
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    tx = lambda x: 512 + (x - cx) * k  # noqa: E731
    ty = lambda y: 512 - 20 + (y - cy) * k  # noqa: E731
    moved = [[tuple((tx(x), ty(y)) for x, y in seg) for seg in st] for st in strokes]
    return ''.join(sweep(st, w * k, n) for st in moved), (tx(DOT[0]), ty(DOT[1]), round(dot_r * k))

def svg(path, dot, tile=TILE, ink=INK, gold=GOLD):
    x, y, r = dot
    rect = f'<rect width="1024" height="1024" rx="224" fill="{tile}"/>' if tile else ''
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024">{rect}'
            f'<path d="{path}" fill="{ink}"/><circle cx="{x:.0f}" cy="{y:.0f}" r="{r}" fill="{gold}"/></svg>\n')

def main():
    here = os.path.dirname(os.path.abspath(__file__))
    big = build([STEM, ARM, LEG], 92, 90, 46, 0.62)
    small = build([STEM, ARM, LEG], 212, 16, 86, 0.62)
    tiny = build(TINY, 250, 12, 100, 0.76)
    files = {
        'mark-large.svg': svg(*big),
        'mark-small.svg': svg(*small),
        'mark-tiny.svg': svg(*tiny),
        'mark-mono-cream.svg': svg(*big, gold=INK),
        'mark-mono-dark.svg': svg(*big, tile=None, ink=TILE, gold=TILE),
    }
    for name, text in files.items():
        with open(os.path.join(here, name), 'w') as f:
            f.write(text)
    print('wrote', ', '.join(files))

if __name__ == '__main__':
    main()
