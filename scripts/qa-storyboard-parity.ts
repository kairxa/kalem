import { readFileSync } from 'node:fs';
import {
  formatSheet,
  layoutStoryboard,
  parseStoryboard,
  serializeStoryboard,
} from '../src/lib/storyboard/index';
import type { ComicFormat } from '../src/lib/ipc/types/ComicFormat';
import type { PageSide } from '../src/lib/ipc/types/PageSide';

interface DiffCase {
  name: string;
  format: ComicFormat;
  first_page_side: PageSide;
  first_folio: number;
  page_target: number | null;
  codex_names: string[];
  body: string;
  expect: {
    has_bom: boolean;
    newline: string;
    has_conflict_markers: boolean;
    diagnostics: string[];
    blocks: Array<{
      kind: string;
      label: string | null;
      spread_meta?: Record<string, unknown>;
      rough?: string;
      rough_underlay?: string;
      prior_rough_leading?: string;
      prior_rough_trailing?: string;
      has_reveal: boolean;
      critic_crosses_boundary: boolean;
      panels: Array<{
        label: string | null;
        has_reveal: boolean;
        lines: Array<Record<string, unknown>>;
      }>;
    }>;
    layout: {
      lead_side: string;
      trail_side: string;
      page_count: number;
      script_only: boolean;
      straddle_blocks: number[];
      reveal_passes: number;
      reveal_warns: number;
      next_chapter: unknown;
      rows: unknown[];
    };
    sheet_lettering: string;
    sheet_full: string;
    sheet_balloons: string;
    sheet_balloons_sfx: string;
  };
}

function canonicalize(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(canonicalize);
  if (value !== null && typeof value === 'object') {
    const out: Record<string, unknown> = {};
    for (const k of Object.keys(value as Record<string, unknown>).sort()) {
      const v = (value as Record<string, unknown>)[k];
      if (v !== undefined) out[k] = canonicalize(v);
    }
    return out;
  }
  return value;
}

function assertEq(label: string, got: unknown, want: unknown): void {
  const a = JSON.stringify(canonicalize(got));
  const b = JSON.stringify(canonicalize(want));
  if (a !== b) {
    throw new Error(`Parity mismatch at ${label}:\n  TS:   ${a}\n  Rust: ${b}`);
  }
}

const inputPath = process.argv[2];
if (!inputPath) {
  console.error('usage: bun scripts/qa-storyboard-parity.ts <rust-cases.json>');
  process.exit(2);
}

const parsedSuite = JSON.parse(readFileSync(inputPath, 'utf8')) as { cases: DiffCase[] };
const cases = parsedSuite.cases;
if (!Array.isArray(cases) || cases.length === 0) {
  console.error('storyboard parity: empty case list');
  process.exit(1);
}

for (const c of cases) {
  const doc = parseStoryboard(c.body, c.codex_names);
  assertEq(`${c.name}.serialize`, serializeStoryboard(doc), c.body);
  assertEq(`${c.name}.has_bom`, doc.has_bom, c.expect.has_bom);
  assertEq(`${c.name}.newline`, doc.newline, c.expect.newline);
  assertEq(`${c.name}.has_conflict_markers`, doc.has_conflict_markers, c.expect.has_conflict_markers);
  assertEq(
    `${c.name}.diagnostics`,
    doc.diagnostics.map((d) => d.kind),
    c.expect.diagnostics,
  );

  const tsBlocks = doc.blocks.map((b) => {
    const out: Record<string, unknown> = {
      kind: b.kind,
      label: b.label,
    };
    if (b.spread_meta) out.spread_meta = b.spread_meta;
    if (b.rough) out.rough = b.rough.path;
    if (b.rough_underlay) out.rough_underlay = b.rough_underlay.path;
    if (b.prior_rough_leading) out.prior_rough_leading = b.prior_rough_leading.path;
    if (b.prior_rough_trailing) out.prior_rough_trailing = b.prior_rough_trailing.path;
    out.has_reveal = b.has_reveal;
    out.critic_crosses_boundary = b.critic_crosses_boundary;
    out.panels = b.panels.map((p) => ({
      label: p.label,
      has_reveal: p.has_reveal,
      lines: p.lines
        .filter((l) => l.kind !== 'blank')
        .map((l) => {
          const line: Record<string, unknown> = {
            kind: l.kind,
            cues: l.cues,
          };
          if (l.speaker !== undefined) line.speaker = l.speaker;
          if (l.modifier !== undefined) line.modifier = l.modifier;
          if (l.delimiter !== undefined) line.delimiter = l.delimiter;
          line.text = l.text;
          return line;
        }),
    }));
    return out;
  });
  assertEq(`${c.name}.blocks`, tsBlocks, c.expect.blocks);

  const laid = layoutStoryboard(
    doc,
    c.format,
    c.first_page_side,
    c.first_folio,
    c.page_target,
  );
  assertEq(
    `${c.name}.layout`,
    {
      lead_side: laid.lead_side,
      trail_side: laid.trail_side,
      page_count: laid.page_count,
      script_only: laid.script_only,
      straddle_blocks: laid.straddle_blocks,
      reveal_passes: laid.reveal_passes,
      reveal_warns: laid.reveal_warns,
      next_chapter: laid.next_chapter,
      rows: laid.rows.map((r) => ({ kind: r.kind, turn_after: r.turn_after, slots: r.slots })),
    },
    c.expect.layout,
  );

  assertEq(`${c.name}.sheet_lettering`, formatSheet(doc, laid, 'lettering'), c.expect.sheet_lettering);
  assertEq(`${c.name}.sheet_full`, formatSheet(doc, laid, 'full'), c.expect.sheet_full);
  assertEq(`${c.name}.sheet_balloons`, formatSheet(doc, laid, 'balloons', false), c.expect.sheet_balloons);
  assertEq(
    `${c.name}.sheet_balloons_sfx`,
    formatSheet(doc, laid, 'balloons', true),
    c.expect.sheet_balloons_sfx,
  );
}

console.log(`ok   storyboard Rust<->TS parity: ${cases.length}/${cases.length} docs matched`);
