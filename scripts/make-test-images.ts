import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { deflateSync } from 'node:zlib';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const outDir = join(root, 'e2e/fixtures/images');
const researchDir = join(root, 'e2e/fixtures/research');
const mockFile = join(root, 'src/dev/mock-images.ts');

const JPEG_B64 =
  '/9j/4AAQSkZJRgABAQAAAQABAAD/4gHYSUNDX1BST0ZJTEUAAQEAAAHIAAAAAAQwAABtbnRyUkdCIFhZWiAH4AABAAEAAAAAAABhY3NwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQAA9tYAAQAAAADTLQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAlkZXNjAAAA8AAAACRyWFlaAAABFAAAABRnWFlaAAABKAAAABRiWFlaAAABPAAAABR3dHB0AAABUAAAABRyVFJDAAABZAAAAChnVFJDAAABZAAAAChiVFJDAAABZAAAAChjcHJ0AAABjAAAADxtbHVjAAAAAAAAAAEAAAAMZW5VUwAAAAgAAAAcAHMAUgBHAEJYWVogAAAAAAAAb6IAADj1AAADkFhZWiAAAAAAAABimQAAt4UAABjaWFlaIAAAAAAAACSgAAAPhAAAts9YWVogAAAAAAAA9tYAAQAAAADTLXBhcmEAAAAAAAQAAAACZmYAAPKnAAANWQAAE9AAAApbAAAAAAAAAABtbHVjAAAAAAAAAAEAAAAMZW5VUwAAACAAAAAcAEcAbwBvAGcAbABlACAASQBuAGMALgAgADIAMAAxADb/2wBDAAYEBQYFBAYGBQYHBwYIChAKCgkJChQODwwQFxQYGBcUFhYaHSUfGhsjHBYWICwgIyYnKSopGR8tMC0oMCUoKSj/2wBDAQcHBwoIChMKChMoGhYaKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCj/wAARCAAIAAgDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAf/xAAgEAABAwQCAwAAAAAAAAAAAAABAgMEAAUREgYxIUKB/8QAFQEBAQAAAAAAAAAAAAAAAAAABAX/xAAbEQACAgMBAAAAAAAAAAAAAAACEQEhABIxwf/aAAwDAQACEQMRAD8AkkqRZVcYiMR4j6L2l0l+QSdFoyrAA278o9R0fqlKpAGjuZcu775hiLZVn//Z';
const WEBP_B64 =
  'UklGRgACAABXRUJQVlA4WAoAAAAgAAAAAAAAAAAASUNDUMgBAAAAAAHIAAAAAAQwAABtbnRyUkdCIFhZWiAH4AABAAEAAAAAAABhY3NwAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQAA9tYAAQAAAADTLQAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAlkZXNjAAAA8AAAACRyWFlaAAABFAAAABRnWFlaAAABKAAAABRiWFlaAAABPAAAABR3dHB0AAABUAAAABRyVFJDAAABZAAAAChnVFJDAAABZAAAAChiVFJDAAABZAAAAChjcHJ0AAABjAAAADxtbHVjAAAAAAAAAAEAAAAMZW5VUwAAAAgAAAAcAHMAUgBHAEJYWVogAAAAAAAAb6IAADj1AAADkFhZWiAAAAAAAABimQAAt4UAABjaWFlaIAAAAAAAACSgAAAPhAAAts9YWVogAAAAAAAA9tYAAQAAAADTLXBhcmEAAAAAAAQAAAACZmYAAPKnAAANWQAAE9AAAApbAAAAAAAAAABtbHVjAAAAAAAAAAEAAAAMZW5VUwAAACAAAAAcAEcAbwBvAGcAbABlACAASQBuAGMALgAgADIAMAAxADZWUDhMEQAAAC8AAAAAB9DRoren/4GI6H8AAA==';

const CRC = new Uint32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf: Uint8Array): number {
  let c = 0xffffffff;
  for (const b of buf) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type: string, data: Uint8Array): Buffer {
  const out = Buffer.alloc(12 + data.length);
  out.writeUInt32BE(data.length, 0);
  out.write(type, 4, 'latin1');
  out.set(data, 8);
  out.writeUInt32BE(crc32(out.subarray(4, 8 + data.length)), 8 + data.length);
  return out;
}

type Px = (x: number, y: number) => [number, number, number, number];

function png(w: number, h: number, alpha: boolean, px: Px): Buffer {
  const bpp = alpha ? 4 : 3;
  const raw = Buffer.alloc(h * (1 + w * bpp));
  let prev = Buffer.alloc(w * bpp);
  for (let y = 0; y < h; y++) {
    const row = Buffer.alloc(w * bpp);
    for (let x = 0; x < w; x++) {
      const p = px(x, y);
      for (let i = 0; i < bpp; i++) row[x * bpp + i] = p[i];
    }
    const o = y * (1 + w * bpp);
    raw[o] = 2;
    for (let i = 0; i < row.length; i++) raw[o + 1 + i] = (row[i] - prev[i]) & 0xff;
    prev = row;
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = alpha ? 6 : 2;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', new Uint8Array()),
  ]);
}

function bmp(w: number, h: number, px: Px): Buffer {
  const stride = Math.ceil((w * 3) / 4) * 4;
  const size = 54 + stride * h;
  const out = Buffer.alloc(size);
  out.write('BM', 0, 'latin1');
  out.writeUInt32LE(size, 2);
  out.writeUInt32LE(54, 10);
  out.writeUInt32LE(40, 14);
  out.writeInt32LE(w, 18);
  out.writeInt32LE(h, 22);
  out.writeUInt16LE(1, 26);
  out.writeUInt16LE(24, 28);
  out.writeUInt32LE(stride * h, 34);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const [r, g, b] = px(x, h - 1 - y);
      const o = 54 + y * stride + x * 3;
      out[o] = b;
      out[o + 1] = g;
      out[o + 2] = r;
    }
  }
  return out;
}

const lerp = (a: number, b: number, t: number) => Math.round(a + (b - a) * t);

const DOTS = [
  [220, 640, 14], [420, 700, 10], [610, 660, 12], [800, 730, 9], [980, 650, 13], [1180, 710, 11],
  [1350, 670, 14], [1490, 740, 9], [330, 790, 8], [720, 810, 10], [1090, 800, 8],
];
const lanterns: Px = (x, y) => {
  for (const [cx, cy, r] of DOTS) {
    const d = Math.hypot(x - cx, y - cy);
    if (d <= r) return [lerp(255, 232, d / r), lerp(214, 150, d / r), lerp(120, 60, d / r), 255];
  }
  const band = Math.floor(y / 75);
  const t = band / 11;
  return [lerp(10, 36, t), lerp(18, 52, t), lerp(48, 96, t), 255];
};
const wide: Px = (_x, y) => {
  const band = Math.floor(y / 150);
  return [lerp(30, 200, band / 7), lerp(60, 150, band / 7), lerp(90, 90, band / 7), 255];
};
const small: Px = (x, y) => [(x * 4) & 255, (y * 5) & 255, 120, 255];
const alphaPx: Px = (x, y) => {
  const d = Math.hypot(x - 100, y - 100);
  return [232, 163, 61, d > 90 ? 0 : d > 70 ? 128 : 255];
};
const tall: Px = (_x, y) => {
  const t = Math.floor(y / 250) / 7;
  return [lerp(236, 180, t), lerp(226, 160, t), lerp(200, 130, t), 255];
};
const plain: Px = (x) => [x * 6, 90, 180 - x * 4, 255];
const shiomi: Px = (x, y) => {
  const coast = 380 + 120 * Math.sin(x / 170) + 40 * Math.sin(x / 53);
  for (const [cx, cy] of [[300, 520], [610, 600], [900, 470]]) if (Math.hypot(x - cx, y - cy) <= 9) return [190, 60, 40, 255];
  if (x >= 560 && x <= 572 && y > coast && y < coast + 150) return [90, 70, 50, 255];
  if (y > coast) return x % 100 === 0 || y % 100 === 0 ? [150, 175, 190, 255] : [lerp(40, 70, (y - coast) / 420), lerp(90, 130, (y - coast) / 420), lerp(130, 160, (y - coast) / 420), 255];
  return x % 100 === 0 || y % 100 === 0 ? [190, 175, 140, 255] : [226, 214, 182, 255];
};

const SVG = '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><circle cx="32" cy="32" r="28" fill="#e8a33d"/></svg>\n';

interface Spec {
  dir?: string;
  key: string;
  file: string;
  bytes: Buffer;
  width: number;
  height: number;
  format: string;
}
const specs: Spec[] = [
  { key: 'lanterns', file: 'lanterns-1600x900.png', bytes: png(1600, 900, false, lanterns), width: 1600, height: 900, format: 'png' },
  { key: 'small', file: 'small-64x48.png', bytes: png(64, 48, false, small), width: 64, height: 48, format: 'png' },
  { key: 'wide', file: 'wide-2400x1200.png', bytes: png(2400, 1200, false, wide), width: 2400, height: 1200, format: 'png' },
  { key: 'tall', file: 'tall-400x2000.png', bytes: png(400, 2000, false, tall), width: 400, height: 2000, format: 'png' },
  { key: 'alpha', file: 'alpha-200x200.png', bytes: png(200, 200, true, alphaPx), width: 200, height: 200, format: 'png' },
  { key: 'photo', file: 'photo-8x8.jpg', bytes: Buffer.from(JPEG_B64, 'base64'), width: 8, height: 8, format: 'jpeg' },
  { key: 'tiny', file: 'tiny-1x1.webp', bytes: Buffer.from(WEBP_B64, 'base64'), width: 1, height: 1, format: 'webp' },
  { dir: researchDir, key: 'shiomi', file: 'shiomi-map-1200x800.png', bytes: png(1200, 800, false, shiomi), width: 1200, height: 800, format: 'png' },
  { key: 'plain', file: 'plain-40x30.bmp', bytes: bmp(40, 30, plain), width: 40, height: 30, format: 'bmp' },
  { key: 'notAnImage', file: 'not-an-image.png', bytes: Buffer.from('This is plain text, not a PNG.\n'), width: 0, height: 0, format: 'none' },
  { key: 'drawing', file: 'drawing.svg', bytes: Buffer.from(SVG), width: 64, height: 64, format: 'svg' },
  { key: 'empty', file: 'empty.png', bytes: Buffer.alloc(0), width: 0, height: 0, format: 'none' },
  { key: 'notes', file: 'notes.txt', bytes: Buffer.from('Some notes, not an image.\n'), width: 0, height: 0, format: 'none' },
];

mkdirSync(outDir, { recursive: true });
mkdirSync(researchDir, { recursive: true });
for (const s of specs) writeFileSync(join(s.dir ?? outDir, s.file), s.bytes);

const lines = [
  '// GENERATED by scripts/make-test-images.ts: do not edit. The e2e/fixtures/images files as base64.',
  '// `format` is the real format of the bytes (none: not an image; svg: an image Kalem refuses).',
  '',
  'export interface MockImage {',
  '  /** The file name in e2e/fixtures/images (research/ for `shiomi`). */',
  '  file: string;',
  '  b64: string;',
  '  width: number;',
  '  height: number;',
  "  format: 'png' | 'jpeg' | 'webp' | 'bmp' | 'svg' | 'none';",
  '}',
  '',
  'export const MOCK_IMAGES = {',
  ...specs.map((s) => `  ${s.key}: { file: '${s.file}', b64: '${s.bytes.toString('base64')}', width: ${s.width}, height: ${s.height}, format: '${s.format}' },`),
  '} as const satisfies Record<string, MockImage>;',
  '',
  'export type MockImageKey = keyof typeof MOCK_IMAGES;',
  '',
];
writeFileSync(mockFile, lines.join('\n'));
for (const s of specs) console.log(`${s.file}: ${s.bytes.length} bytes`);
