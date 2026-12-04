import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const outDir = join(root, 'e2e/fixtures/research');
const mockFile = join(root, 'src/dev/mock-research-files.ts');

type Size = [number, number];
const A4: Size = [595, 842];

class Page {
  ops: string[] = [];
  text(x: number, y: number, size: number, s: string, bold = false): this {
    const esc = s.replace(/[\\()]/g, (c) => `\\${c}`);
    this.ops.push(`BT /${bold ? 'F2' : 'F1'} ${size} Tf ${x} ${y} Td (${esc}) Tj ET`);
    return this;
  }
  rule(x1: number, y1: number, x2: number, y2: number, width = 0.8): this {
    this.ops.push(`${width} w ${x1} ${y1} m ${x2} ${y2} l S`);
    return this;
  }
  box(x: number, y: number, w: number, h: number, grey: number): this {
    this.ops.push(`${grey} g ${x} ${y} ${w} ${h} re f 0 g`);
    return this;
  }
}

function pdf(pages: Page[], size: Size = A4): Buffer {
  const objs: string[] = [];
  const kids = pages.map((_, i) => `${5 + i * 2} 0 R`).join(' ');
  objs.push('<< /Type /Catalog /Pages 2 0 R >>');
  objs.push(`<< /Type /Pages /Kids [${kids}] /Count ${pages.length} >>`);
  objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>');
  objs.push('<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>');
  pages.forEach((p, i) => {
    const stream = p.ops.join('\n');
    objs.push(
      `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${size[0]} ${size[1]}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents ${6 + i * 2} 0 R >>`,
    );
    objs.push(`<< /Length ${Buffer.byteLength(stream, 'latin1')} >>\nstream\n${stream}\nendstream`);
  });
  let out = '%PDF-1.4\n%\xe2\xe3\xcf\xd3\n';
  const offsets: number[] = [];
  objs.forEach((o, i) => {
    offsets.push(Buffer.byteLength(out, 'latin1'));
    out += `${i + 1} 0 obj\n${o}\nendobj\n`;
  });
  const xref = Buffer.byteLength(out, 'latin1');
  out += `xref\n0 ${objs.length + 1}\n0000000000 65535 f \n`;
  for (const off of offsets) out += `${String(off).padStart(10, '0')} 00000 n \n`;
  out += `trailer\n<< /Size ${objs.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, 'latin1');
}

const OUT = ['05:40', '06:30', '07:20', '08:10', '09:00', '10:30', '12:00', '13:30', '15:00', '16:30', '17:40', '18:50'];
const BACK = ['06:05', '06:55', '07:45', '08:35', '09:25', '10:55', '12:25', '13:55', '15:25', '16:55', '18:05', '19:15'];

function timetable(title: string, from: string, to: string, times: string[], note: string): Page {
  const p = new Page();
  p.text(56, 780, 22, 'Shiomi Harbour Ferry', true).text(56, 756, 11, 'Summer timetable 1989 (invented for Kalem tests)');
  p.rule(56, 744, 539, 744, 1.5);
  p.text(56, 716, 15, title, true);
  p.text(56, 690, 10, 'Departs');
  p.text(180, 690, 10, 'Arrives');
  p.text(300, 690, 10, 'Vessel');
  p.rule(56, 682, 539, 682);
  times.forEach((t, i) => {
    const y = 660 - i * 30;
    if (i % 2 === 0) p.box(56, y - 8, 483, 26, 0.93);
    p.text(60, y, 12, `${t}  ${from}`);
    const [h, m] = t.split(':').map(Number);
    const arr = h * 60 + m + 35;
    p.text(184, y, 12, `${String(Math.floor(arr / 60) % 24).padStart(2, '0')}:${String(arr % 60).padStart(2, '0')}  ${to}`);
    p.text(304, y, 12, i % 3 === 0 ? 'Kapal Lentera' : i % 3 === 1 ? 'Sakura Maru' : 'Little Heron');
  });
  p.rule(56, 296, 539, 296);
  p.text(56, 272, 10, note);
  return p;
}

const ferry = [
  timetable('Outbound: Shiomi to Aoba Island', 'Shiomi', 'Aoba', OUT, 'Sundays and public holidays: add the 19:30 crossing in August.'),
  timetable('Inbound: Aoba Island to Shiomi', 'Aoba', 'Shiomi', BACK, 'The last boat waits for the lantern festival procession.'),
  (() => {
    const p = new Page();
    p.text(56, 780, 22, 'Notes and fares', true);
    p.rule(56, 768, 539, 768, 1.5);
    ['Adult single: 480 yen', 'Child single: 240 yen', 'Bicycle: 120 yen', 'Lantern (large): free, but handle with care'].forEach((s, i) => {
      p.text(60, 736 - i * 28, 13, s);
      p.rule(56, 726 - i * 28, 539, 726 - i * 28, 0.4);
    });
    p.box(56, 560, 483, 90, 0.9).text(70, 620, 12, 'No crossings in a typhoon warning.', true).text(70, 596, 11, 'Ask at the kiosk on the pier. Tickets are not refundable once the boat has left.');
    return p;
  })(),
];

const forty = Array.from({ length: 40 }, (_, i) => {
  const p = new Page();
  p.text(56, 760, 40, `Page ${i + 1}`, true).text(56, 720, 14, `of 40 (a long document for the viewer's render window)`);
  p.rule(56, 700, 539, 700, 2);
  for (let k = 0; k < 14; k++) p.text(56, 660 - k * 36, 12, `Line ${k + 1} of page ${i + 1}: the quick brown ferry crosses the harbour.`);
  return p;
});

const tiny = [new Page().text(30, 150, 14, 'Tiny PDF', true).rule(30, 140, 270, 140)];

const files: { file: string; name: string; bytes: Buffer; mock: boolean }[] = [
  { file: 'ferry-timetable-1989.pdf', name: 'FERRY_PDF', bytes: pdf(ferry), mock: true },
  { file: 'forty-pages.pdf', name: 'FORTY_PDF', bytes: pdf(forty), mock: false },
  { file: 'tiny.pdf', name: 'TINY_PDF', bytes: pdf(tiny, [300, 200]), mock: false },
  { file: 'broken.pdf', name: 'BROKEN_PDF', bytes: Buffer.from('%PDF-1.4\n1 0 obj\n<< /Type /Catalog /Pages 99 0 R >>\nendobj\nthis is not a real pdf\n'), mock: false },
];

mkdirSync(outDir, { recursive: true });
for (const f of files) writeFileSync(join(outDir, f.file), f.bytes);

const docx = Buffer.concat([Buffer.from([0x50, 0x4b, 0x03, 0x04]), Buffer.alloc(60, 0x20)]);
const lines = [
  '// GENERATED by scripts/make-test-pdfs.ts: do not edit. Small research fixtures as base64 (mock seeds).',
  '',
  ...files.filter((f) => f.mock).map((f) => `export const ${f.name} = '${f.bytes.toString('base64')}';`),
  `export const INTERVIEW_DOCX = '${docx.toString('base64')}';`,
  '',
];
writeFileSync(mockFile, lines.join('\n'));
for (const f of files) console.log(`${f.file}: ${f.bytes.length} bytes`);
