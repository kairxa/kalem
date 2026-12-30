import { describe, expect, it } from 'vitest';
import { parseReadonlyMarkdown, stripCriticLinear } from './readonlyMarkdown';

describe('readonlyMarkdown', () => {
  it('renders headings, emphasis, strike, footnotes, escapes, inline images, and inert links safely', () => {
    const md = [
      '# Chapter One',
      '',
      'She wrote *italic*, **bold**, ~~cut~~, `code`, \\*escaped\\*, and [a link](javascript:alert(1)).[^1]',
      '',
      '![Harbor](../_assets/harbor.png) and ![Remote](https://evil.example/x.png)',
      '',
      '<script>alert("xss")</script>',
      '',
      '[^1]: A quiet footnote.',
    ].join('\n');

    const doc = parseReadonlyMarkdown(md, { docPath: 'manuscript/scene.md' });
    expect(doc.truncated).toBe(false);
    expect(doc.blocks[0]).toMatchObject({ kind: 'heading', level: 1 });
    expect(doc.footnotes).toHaveLength(1);
    expect(doc.footnotes[0].label).toBe('1');

    const p1 = doc.blocks[1];
    expect(p1.kind).toBe('paragraph');
    if (p1.kind === 'paragraph') {
      expect(p1.children.find((c) => c.kind === 'strike')).toEqual({
        kind: 'strike',
        children: [{ kind: 'text', text: 'cut' }],
      });
      const link = p1.children.find((c) => c.kind === 'link');
      expect(link).toEqual({ kind: 'link', children: [{ kind: 'text', text: 'a link' }] });
      const fnRef = p1.children.find((c) => c.kind === 'footnoteRef');
      expect(fnRef).toEqual({ kind: 'footnoteRef', label: '1' });
    }

    const p2 = doc.blocks[2];
    expect(p2.kind).toBe('paragraph');
    if (p2.kind === 'paragraph') {
      const imgs = p2.children.filter((c) => c.kind === 'image');
      expect(imgs).toEqual([
        { kind: 'image', alt: 'Harbor', assetPath: '_assets/harbor.png' },
        { kind: 'image', alt: 'Remote', assetPath: null },
      ]);
    }

    const serialized = JSON.stringify(doc.blocks);
    expect(serialized).toContain('<script>');
  });

  it('preserves GFM checklists and tables instead of silently dropping them', () => {
    const md = [
      '- [ ] Check ferry timetable',
      '- [x] Pack the brass lantern',
      '',
      '| Item | Place |',
      '| --- | --- |',
      '| Lantern | Harbor |',
    ].join('\n');
    const doc = parseReadonlyMarkdown(md);
    const flat = JSON.stringify(doc.blocks);
    expect(flat).toContain('[ ] ');
    expect(flat).toContain('Check ferry timetable');
    expect(flat).toContain('[x] ');
    expect(flat).toContain('Pack the brass lantern');
    expect(flat).toContain('Lantern');
    expect(flat).toContain('Harbor');
  });

  it('resolves CriticMarkup cleanly in a single O(N) pass and strips it on oversized fallback', () => {
    const src = 'Hello {>>note<<}{--old--}{~~bad~>good~~} {++added++} {==glow==}!';
    expect(stripCriticLinear(src)).toBe('Hello good added glow!');

    const oversized = 'Hello {>>secret<<} ' + 'x'.repeat(125_000);
    const doc = parseReadonlyMarkdown(oversized);
    expect(doc.truncated).toBe(true);
    expect(JSON.stringify(doc.blocks)).not.toContain('secret');

    const boundary = 'x'.repeat(119_988) + '{>>boundary-secret<<}';
    const docBoundary = parseReadonlyMarkdown(boundary);
    expect(docBoundary.truncated).toBe(true);
    expect(JSON.stringify(docBoundary.blocks)).not.toContain('boundary');
  });

  it('handles 100K chars of adversarial unclosed CriticMarkup and delimiter-heavy brackets in bounded linear time', () => {
    const evil = '{>>'.repeat(20_000) + '{~~'.repeat(10_000) + '[]'.repeat(5_000);
    const t0 = performance.now();
    const doc = parseReadonlyMarkdown(evil);
    const elapsed = performance.now() - t0;
    expect(elapsed).toBeLessThan(1500);
    expect(doc.blocks.length).toBeGreaterThan(0);
    expect(doc.truncated).toBe(true);
  });

  it('formats Kalem comic grammar cleanly and strips spread-meta comments and raw rough links', () => {
    const script = [
      '## Page — Opening',
      '<!-- spread-meta: {"lead_label":"1","trail_label":"2"} -->',
      '### Panel 1',
      '![rough](../_assets/roughs/p1.png)',
      'Rain hits the corrugated roof.',
      'CAPTION: Three days before the storm.',
      'SFX: KRAK!',
      'SITI: Hold the lantern steady.',
    ].join('\n');
    const doc = parseReadonlyMarkdown(script, { comic: true, docPath: 'manuscript/ch1.md' });
    expect(doc.blocks).toEqual([
      { kind: 'comicLine', role: 'page', text: 'Page — Opening' },
      { kind: 'comicLine', role: 'panel', text: 'Panel 1' },
      { kind: 'paragraph', children: [{ kind: 'image', alt: 'rough', assetPath: '_assets/roughs/p1.png' }] },
      { kind: 'comicLine', role: 'plain', text: 'Rain hits the corrugated roof.' },
      { kind: 'comicLine', role: 'caption', text: 'Three days before the storm.' },
      { kind: 'comicLine', role: 'sfx', text: 'KRAK!' },
      { kind: 'comicLine', role: 'dialogue', speaker: 'SITI', text: 'Hold the lantern steady.' },
    ]);
  });
});
