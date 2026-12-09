import { describe, expect, it } from 'vitest';
import suite from '../../../src-tauri/tests/fixtures/contract/storyboard.json' with { type: 'json' };
import {
  formatSheet,
  layoutStoryboard,
  parseStoryboard,
  serializeSpreadMeta,
  serializeStoryboard,
  stripLetteringMarkup,
} from './index';
import type { ComicFormat } from '../ipc/types/ComicFormat';
import type { PageSide } from '../ipc/types/PageSide';
import { scopeCount } from '../stores/compile.svelte';
import { binder } from '../stores/binder.svelte';
import type { BinderTree } from '../ipc/types/BinderTree';

describe('storyboard contract vectors', () => {
  for (const c of suite.cases) {
    it(c.name, () => {
      const doc = parseStoryboard(c.body, c.codex_names);
      expect(serializeStoryboard(doc)).toBe(c.body);
      expect(doc.has_bom).toBe(c.expect.has_bom);
      expect(doc.newline).toBe(c.expect.newline);
      expect(doc.has_conflict_markers).toBe(c.expect.has_conflict_markers);
      expect(doc.diagnostics.map((d) => d.kind)).toEqual(c.expect.diagnostics);

      expect(doc.blocks.length).toBe(c.expect.blocks.length);
      for (let i = 0; i < c.expect.blocks.length; i++) {
        const got = doc.blocks[i];
        const want = c.expect.blocks[i] as Record<string, unknown>;
        expect(got.kind).toBe(want.kind);
        expect(got.label).toBe(want.label);
        expect(got.spread_meta ?? undefined).toEqual(want.spread_meta ?? undefined);
        expect(got.rough?.path ?? undefined).toBe(want.rough ?? undefined);
        expect(got.prior_rough_leading?.path ?? undefined).toBe(want.prior_rough_leading ?? undefined);
        expect(got.prior_rough_trailing?.path ?? undefined).toBe(want.prior_rough_trailing ?? undefined);
        expect(got.has_reveal).toBe(want.has_reveal);
        expect(got.critic_crosses_boundary).toBe(want.critic_crosses_boundary);

        const wantPanels = want.panels as Array<{
          label: string | null;
          has_reveal: boolean;
          lines: Array<Record<string, unknown>>;
        }>;
        expect(got.panels.length).toBe(wantPanels.length);
        for (let p = 0; p < wantPanels.length; p++) {
          const gp = got.panels[p];
          const wp = wantPanels[p];
          expect(gp.label).toBe(wp.label);
          expect(gp.has_reveal).toBe(wp.has_reveal);
          const nonBlank = gp.lines.filter((l) => l.kind !== 'blank');
          expect(nonBlank.length).toBe(wp.lines.length);
          for (let l = 0; l < wp.lines.length; l++) {
            const gl = nonBlank[l];
            const wl = wp.lines[l];
            expect(gl.kind).toBe(wl.kind);
            expect(gl.cues).toEqual(wl.cues);
            expect(gl.speaker ?? undefined).toBe(wl.speaker ?? undefined);
            expect(gl.modifier ?? undefined).toBe(wl.modifier ?? undefined);
            expect(gl.delimiter ?? undefined).toBe(wl.delimiter ?? undefined);
            expect(gl.text).toBe(wl.text);
          }
        }
      }

      const laid = layoutStoryboard(
        doc,
        c.format as ComicFormat,
        c.first_page_side as PageSide,
        c.first_folio,
        c.page_target,
      );
      expect(laid.lead_side).toBe(c.expect.layout.lead_side);
      expect(laid.trail_side).toBe(c.expect.layout.trail_side);
      expect(laid.page_count).toBe(c.expect.layout.page_count);
      expect(laid.script_only).toBe(c.expect.layout.script_only);
      expect(laid.straddle_blocks).toEqual(c.expect.layout.straddle_blocks);
      expect(laid.reveal_passes).toBe(c.expect.layout.reveal_passes);
      expect(laid.reveal_warns).toBe(c.expect.layout.reveal_warns);
      expect(laid.next_chapter).toEqual(c.expect.layout.next_chapter);
      expect(
        laid.rows.map((r) => ({ kind: r.kind, turn_after: r.turn_after, slots: r.slots })),
      ).toEqual(c.expect.layout.rows);

      expect(formatSheet(doc, laid, 'lettering')).toBe(c.expect.sheet_lettering);
      expect(formatSheet(doc, laid, 'full')).toBe(c.expect.sheet_full);
    });
  }

  it('escapes HTML comment terminators in spread-meta', () => {
    const line = serializeSpreadMeta({
      lead_label: 'A --> B\nC',
      trail_label: '<!-- evil -->',
      rough_side: 'leading',
    });
    expect(line.slice(4, -3)).not.toContain('-->');
    expect(line).not.toContain('\n');
    const doc = parseStoryboard(`## Spread\n${line}\n`);
    expect(doc.blocks[0].spread_meta).toEqual({
      lead_label: 'A --> BC',
      trail_label: '<!-- evil -->',
      rough_side: 'leading',
    });
  });

  it('strips inline markup cleanly for lettering', () => {
    expect(stripLetteringMarkup('***Hey!*** [[ren|Ren]] {--no--}{++yes++}')).toBe('Hey! Ren yes');
  });

  it('binder.applyMeta updates doc_type, compile, and comic live on the tree', () => {
    const tree: BinderTree = {
      manuscript: {
        id: 'ms',
        kind: 'folder',
        title: 'Manuscript',
        path: 'manuscript',
        label: null,
        status: null,
        trashed_from: null,
        counts: { words: 0, chars: 0 },
        synopsis: null,
        keywords: [],
        meta: {},
        doc_type: null,
        compile: true,
        children: [
          {
            id: 'd1',
            kind: 'doc',
            title: 'Ch 1',
            path: 'manuscript/d1.md',
            label: null,
            status: null,
            trashed_from: null,
            counts: { words: 0, chars: 0 },
            synopsis: null,
            keywords: [],
            meta: {},
            doc_type: null,
            compile: true,
            children: [],
          },
        ],
      },
      trash: [],
    };
    binder.setTree(tree);
    binder.applyMeta('d1', {
      id: 'd1',
      title: 'Ch 1',
      label: null,
      status: 'rough',
      synopsis: null,
      keywords: [],
      target: null,
      meta: {},
      trashed_from: null,
      doc_type: 'comic',
      compile: false,
      comic: { format: 'manga', first_page_side: 'left', first_folio: 3, page_target: 24 },
    });
    const updated = binder.find('d1')?.node;
    expect(updated?.doc_type).toBe('comic');
    expect(updated?.compile).toBe(false);
    expect(updated?.comic).toEqual({
      format: 'manga',
      first_page_side: 'left',
      first_folio: 3,
      page_target: 24,
    });
  });

  it('excludes type: comic from prose compile scope counts', () => {
    const tree: BinderTree = {
      manuscript: {
        id: 'ms',
        kind: 'folder',
        title: 'Manuscript',
        path: 'manuscript',
        label: null,
        status: null,
        trashed_from: null,
        counts: { words: 0, chars: 0 },
        synopsis: null,
        keywords: [],
        meta: {},
        doc_type: null,
        compile: true,
        children: [
          {
            id: 'p1',
            kind: 'doc',
            title: 'Prose',
            path: 'manuscript/p1.md',
            label: null,
            status: null,
            trashed_from: null,
            counts: { words: 10, chars: 50 },
            synopsis: null,
            keywords: [],
            meta: {},
            doc_type: null,
            compile: true,
            children: [],
          },
          {
            id: 'c1',
            kind: 'doc',
            title: 'Comic',
            path: 'manuscript/c1.md',
            label: null,
            status: null,
            trashed_from: null,
            counts: { words: 10, chars: 50 },
            synopsis: null,
            keywords: [],
            meta: {},
            doc_type: 'comic',
            compile: true,
            children: [],
          },
        ],
      },
      trash: [],
    };
    expect(scopeCount(tree, { kind: 'manuscript' })).toEqual({ docs: 1, excluded: 1 });
    expect(scopeCount(tree, { kind: 'collection', id: 'col' }, ['p1', 'c1'])).toEqual({
      docs: 1,
      excluded: 1,
    });
  });
});
