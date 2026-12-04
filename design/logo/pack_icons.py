#!/usr/bin/env python3
"""Packs the rendered PNGs (render.mjs) into the app's icon files in src-tauri/icons/.

    bun design/logo/render.mjs design/logo /tmp/kalem-icons && python3 design/logo/pack_icons.py /tmp/kalem-icons

icon.ico holds one image per size, each from its own master (16 tiny, 24 and 32 small, 48 and up large: render.mjs
picks), so Windows shows the drawing made for the size it needs. icon.icns (macOS) and the PNGs Tauri lists come from
the same renders.
"""
import os
import shutil
import struct
import sys

src = sys.argv[1]
dst = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..', 'src-tauri', 'icons')
png = lambda s: open(os.path.join(src, f'{s}.png'), 'rb').read()  # noqa: E731

sizes = [16, 24, 32, 48, 64, 128, 256]
data = [png(s) for s in sizes]
head = struct.pack('<HHH', 0, 1, len(sizes))
offset = 6 + 16 * len(sizes)
entries = b''
for s, d in zip(sizes, data):
    entries += struct.pack('<BBBBHHII', s % 256, s % 256, 0, 0, 1, 32, len(d), offset)
    offset += len(d)
with open(os.path.join(dst, 'icon.ico'), 'wb') as f:
    f.write(head + entries + b''.join(data))

chunks = [(b'icp4', 16), (b'icp5', 32), (b'ic11', 32), (b'ic12', 64), (b'ic07', 128), (b'ic13', 256), (b'ic08', 256),
          (b'ic14', 512), (b'ic09', 512), (b'ic10', 1024)]
body = b''.join(t + struct.pack('>I', 8 + len(png(s))) + png(s) for t, s in chunks)
with open(os.path.join(dst, 'icon.icns'), 'wb') as f:
    f.write(b'icns' + struct.pack('>I', 8 + len(body)) + body)

PNGS = {'32x32.png': 32, '64x64.png': 64, '128x128.png': 128, '128x128@2x.png': 256, 'icon.png': 512,
                'StoreLogo.png': 50, 'Square30x30Logo.png': 30, 'Square44x44Logo.png': 44, 'Square71x71Logo.png': 71,
                'Square89x89Logo.png': 89, 'Square107x107Logo.png': 107, 'Square142x142Logo.png': 142,
                'Square150x150Logo.png': 150, 'Square284x284Logo.png': 284, 'Square310x310Logo.png': 310}
for name, s in PNGS.items():
    shutil.copyfile(os.path.join(src, f'{s}.png'), os.path.join(dst, name))
shutil.copyfile(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'mark-large.svg'), os.path.join(dst, 'source.svg'))
print(f'packed icon.ico ({", ".join(map(str, sizes))}), icon.icns and {len(PNGS)} PNGs')
