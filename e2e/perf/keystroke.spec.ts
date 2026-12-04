import type { Page, TestInfo } from '@playwright/test';

import { ANNOTATED_LONG_COUNTS } from '../../src/dev/mock-annotated';
import { PERF_CODEX_SIZE, PERF_DOC_TITLE, PERF_LARGE_TITLE, PERF_LORE_COUNT } from '../../src/dev/mock-backend';
import { expect, test } from '../fixtures';
import { diskFile, mock } from '../helpers/ipc';
import { cmDoc, frames, notesSettled, openSample, openScene, setCaret, ui } from '../helpers/ui';
import { expectLatency, judgeLatency, KEYS_BUDGET, LARGE_BUDGET, type LatencyBudget } from './latency';

test.use({ motion: 'on' });

const KEYS = 200;

async function openPerfScene(page: Page, entries = PERF_CODEX_SIZE, title = PERF_DOC_TITLE, minKb = 58, strict = true) {
  const u = await openSample(page);
  await u.node('Chapter 1: The Last Ferry').waitFor();
  await openScene(page, title);
  const file = (await diskFile(page, `/${title}.md`))!;
  const kb = new TextEncoder().encode(file).length / 1024;
  expect(kb).toBeGreaterThan(minKb);
  await u.editor.click();
  await page.keyboard.press('Control+End');
  await page.keyboard.press('PageUp');
  if (!strict) {
    expect(await mock.codex(page)).toHaveLength(entries);
    return kb;
  }
  const bold = page.locator('[data-testid="editor-host"] .cm-line', { hasText: 'Bold and soft words.' });
  await expect(bold.first()).toBeAttached();
  expect(await bold.first().textContent()).not.toContain('**');
  expect(await mock.codex(page)).toHaveLength(entries);
  await expect(page.locator('[data-testid="editor-host"] .cm-codex-mention').first()).toBeAttached();
  expect(await page.locator('[data-testid="editor-host"] .cm-codex-mention').count()).toBeGreaterThan(20);
  return kb;
}

const SAMPLES = Math.max(1, Number(process.env.KALEM_PERF_SAMPLES ?? 3));

async function probe(page: Page, text: string) {
  await page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    frameProbe.clear();
    (window as unknown as { __stopProbe: () => void }).__stopProbe = frameProbe.start();
  });
  await page.keyboard.type(text, { delay: 25 });
  await page.waitForTimeout(100);
  return page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    (window as unknown as { __stopProbe: () => void }).__stopProbe();
    return { ...frameProbe.stats(), samples: frameProbe.samples };
  });
}

async function measure(page: Page, testInfo: TestInfo, label: string, kb: number, typed?: string, budget: LatencyBudget = KEYS_BUDGET) {
  await page.keyboard.type('warm up ', { delay: 20 });
  await page.evaluate(async () => {
    const { frameProbe } = await import('/src/lib/editor/perf.ts');
    frameProbe.clear();
  });
  const text = typed ?? 'Kai menulis **surat**. The lantern swung. '.repeat(Math.ceil(KEYS / 40)).slice(0, KEYS);
  const runs: Awaited<ReturnType<typeof probe>>[] = [];
  for (let i = 0; i < SAMPLES; i++) runs.push(await probe(page, text));

  const verdict = judgeLatency(label, runs.map((r) => r.samples), budget, `on ${kb.toFixed(0)} KB`);
  console.log(verdict.summary);
  testInfo.annotations.push({ type: 'perf', description: verdict.summary });
  await testInfo.attach(`keystroke-latency-${label}.json`, { body: JSON.stringify(runs, null, 2), contentType: 'application/json' });

  for (const r of runs) expect(r.n, verdict.summary).toBeGreaterThanOrEqual(text.length * 0.9);
  expectLatency(verdict, budget, 'key');
}

for (const style of ['book', 'spaced'] as const) {
  test.describe(`paragraphs: ${style}`, () => {
    test.use({ mockConfig: { seed: 'perf', settings: { paragraphStyle: style } } });

    test(`keydown → frame on the 60 KB fixture (write view, live styling, ${style})`, async ({ page }, testInfo) => {
      const kb = await openPerfScene(page);
      await expect(ui(page).cmEditor).toHaveAttribute('data-paragraphs', style);
      const u = ui(page);
      await page.keyboard.type('Kai ');
      await expect(u.codexCard).toBeVisible();
      await expect(u.synopsisNote).toBeVisible();
      await expect(u.leader('synopsis')).toHaveCount(1);
      await expect(u.leader('codex')).toHaveCount(1);
      await page.waitForTimeout(400);
      await measure(page, testInfo, `write-${style}`, kb);
      await expect(u.codexCard, 'the card showed all along').toBeVisible();
      await expect(u.leader('codex')).toHaveCount(1);
    });

    test(`keydown → frame on the 60 KB fixture (focus mode, ${style})`, async ({ page }, testInfo) => {
      const kb = await openPerfScene(page);
      await page.keyboard.press('Control+Period');
      await expect(ui(page).app).toHaveAttribute('data-focus', 'true');
      await expect(page.locator('.cm-focus-dim').first()).toBeAttached();
      await expect(ui(page).cmEditor).toHaveAttribute('data-paragraphs', style);
      await page.waitForTimeout(600);
      await measure(page, testInfo, `focus-${style}`, kb);
    });
  });
}

test.describe('M5a #13: formatting marks never, and bold toggles', () => {
  test.use({ mockConfig: { seed: 'perf', settings: { formattingMarks: 'never', paragraphStyle: 'book', hintsSeen: ['bubble'] } } });

  test('keydown → frame on the 60 KB fixture (write view, never mode, book)', async ({ page }, testInfo) => {
    const kb = await openPerfScene(page);
    const u = ui(page);
    await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
    await expect(page.locator('.cm-editor[data-marks="never"]')).toHaveCount(1);
    await page.keyboard.type('Kai ');
    await expect(u.codexCard).toBeVisible();
    await page.waitForTimeout(400);
    await measure(page, testInfo, 'write-never-book', kb);
    await expect(u.codexCard, 'the card showed all along').toBeVisible();
    expect(await page.locator('[data-testid="editor-host"] .cm-codex-mention').count()).toBeGreaterThan(20);
  });

  test('bold toggle on 20 different words: each transaction to the next frame, on the keystroke budget', async ({ page }, testInfo) => {
    const kb = await openPerfScene(page);
    const doc = await cmDoc(page);
    const half = Math.floor(doc.length / 2);
    const words: [number, number][] = [];
    for (const m of doc.slice(half).matchAll(/(?<![*_~`\[(\w])[A-Za-z]{6,9}(?![*_~`\])\w])/g)) {
      const from = half + m.index!;
      if (!words.length || from - words.at(-1)![1] > 300) words.push([from, from + m[0].length]);
      if (words.length === 20) break;
    }
    expect(words).toHaveLength(20);
    await page.evaluate(async () => {
      const { frameProbe } = await import('/src/lib/editor/perf.ts');
      frameProbe.clear();
      (window as unknown as { __stopProbe: () => void }).__stopProbe = frameProbe.start();
    });
    await page.keyboard.down('Control');
    await frames(page, 2);
    await page.evaluate(async () => {
      const { frameProbe } = await import('/src/lib/editor/perf.ts');
      frameProbe.clear();
    });
    for (const [from, to] of [...words].reverse()) {
      await setCaret(page, from, to, { scrollIntoView: true });
      await notesSettled(page);
      await page.keyboard.press('b', { delay: 25 });
      await frames(page, 2);
    }
    await page.keyboard.up('Control');
    const stats = await page.evaluate(async () => {
      const { frameProbe } = await import('/src/lib/editor/perf.ts');
      (window as unknown as { __stopProbe: () => void }).__stopProbe();
      return { ...frameProbe.stats(), samples: frameProbe.samples };
    });
    const verdict = judgeLatency('bold toggle', [stats.samples], KEYS_BUDGET, `on ${kb.toFixed(0)} KB`);
    console.log(verdict.summary);
    testInfo.annotations.push({ type: 'perf', description: verdict.summary });
    expect(stats.n, 'every toggle was measured, and only those').toBe(20);
    const after = await cmDoc(page);
    for (const [from, to] of words) expect(after.includes(`**${doc.slice(from, to)}**`)).toBe(true);
    expectLatency(verdict, KEYS_BUDGET, 'toggle');
  });
});

test.describe('M4 #10: switching to the 60 KB scene with 200 entries', () => {
  test.use({ mockConfig: { seed: 'perf' } });

  test('click → its first line painted, marked, ≤ 150 ms (p95 of 10)', async ({ page }, testInfo) => {
    const u = await openSample(page);
    const times: number[] = [];
    for (let i = 0; i < 10; i++) {
      await openScene(page, 'Platform at Dusk');
      await page.evaluate(() => {
        (window as unknown as { __switchMs: Promise<number> }).__switchMs = new Promise<number>((done) => {
          addEventListener(
            'pointerdown',
            () => {
              const t0 = performance.now();
              const tick = () => {
                const first = document.querySelector('[data-testid="editor-host"] .cm-line');
                const marked = document.querySelector('[data-testid="editor-host"] .cm-codex-mention');
                if (first?.textContent?.startsWith('The ferry groaned') && marked) done(performance.now() - t0);
                else requestAnimationFrame(tick);
              };
              requestAnimationFrame(tick);
            },
            { capture: true, once: true },
          );
        });
      });
      await u.node(PERF_DOC_TITLE).click();
      times.push(await page.evaluate(() => (window as unknown as { __switchMs: Promise<number> }).__switchMs));
      await expect(u.sceneTitle).toHaveText(PERF_DOC_TITLE);
    }
    const sorted = [...times].sort((a, b) => a - b);
    const p95 = sorted[Math.ceil(sorted.length * 0.95) - 1];
    const summary = `codex switch: 10 switches to the 60 KB scene (200 entries), click → first line painted and marked p50 ${sorted[4].toFixed(0)} ms, p95 ${p95.toFixed(0)} ms (budget 150)`;
    console.log(summary);
    testInfo.annotations.push({ type: 'perf', description: summary });
    expect(p95, summary).toBeLessThanOrEqual(150);
  });
});

test.describe('M6a #26: the annotated 60 KB scene', () => {
  const LONG = 'Long Night (annotated)';
  test.use({ viewport: { width: 1440, height: 900 } });

  async function openLongNight(page: Page) {
    const u = await openSample(page);
    await u.node('Chapter 1: The Last Ferry').waitFor();
    await openScene(page, LONG);
    const file = (await diskFile(page, `/${LONG}.md`))!;
    const kb = new TextEncoder().encode(file).length / 1024;
    expect(kb).toBeGreaterThan(58);
    expect((file.match(/\{>>/g) ?? []).length).toBe(ANNOTATED_LONG_COUNTS.comments);
    expect((file.match(/^\[\^\d+\]: /gm) ?? []).length).toBe(ANNOTATED_LONG_COUNTS.footnotes);
    expect((file.match(/\{\+\+|\{--|\{~~/g) ?? []).length).toBe(ANNOTATED_LONG_COUNTS.suggestions);
    const doc = await cmDoc(page);
    const prose = doc.indexOf('\n\n[^1]: ');
    const at = doc.indexOf('\n\n', Math.floor(prose / 2)) + 2;
    await setCaret(page, at, at, { scrollIntoView: true });
    await u.editor.focus();
    await notesSettled(page);
    await expect(page.locator('[data-testid="editor-host"] .cm-critic-highlight').first()).toBeAttached();
    await expect(u.review.commentNote.first(), 'at least one comment note is visible before measuring').toBeVisible();
    expect(await u.review.commentNote.count()).toBeGreaterThanOrEqual(1);
    return { u, kb };
  }

  for (const marks of ['active-line', 'never'] as const) {
    test.describe(`marks ${marks}`, () => {
      test.use({ mockConfig: { seed: 'perf-annotated', settings: { paragraphStyle: 'book', formattingMarks: marks, hintsSeen: ['bubble'] } } });

      test(`keydown → frame on Long Night (annotated), book, ${marks}`, async ({ page }, testInfo) => {
        const { u, kb } = await openLongNight(page);
        await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
        await expect(page.locator(`.cm-editor[data-marks="${marks}"]`)).toHaveCount(1);
        await page.waitForTimeout(400);
        await measure(page, testInfo, `annotated-${marks}`, kb, 'Kai menulis surat. The lantern swung. '.repeat(6).slice(0, KEYS));
        await expect(u.review.commentNote.first(), 'the notes showed all along').toBeVisible();
      });
    });
  }

  test.describe('typing in a comment note', () => {
    test.use({ mockConfig: { seed: 'perf-annotated', settings: { paragraphStyle: 'book', formattingMarks: 'never', hintsSeen: ['bubble'] } } });

    async function textareaWork(page: Page, text: string): Promise<{ work: number[]; raw: number[] }> {
      await page.evaluate(() => {
        const w = window as unknown as { __kw: { k: number; inEnd: number; raf: number; done: number }[]; __kwStop: () => void };
        w.__kw = [];
        let cur: { k: number; inEnd: number; raf: number; done: number } | null = null;
        const ch = new MessageChannel();
        ch.port1.onmessage = () => {
          if (!cur) return;
          cur.done = performance.now();
          w.__kw.push(cur);
        };
        const down = () => {
          const c = { k: performance.now(), inEnd: NaN, raf: NaN, done: NaN };
          cur = c;
          requestAnimationFrame(() => {
            c.raf = performance.now();
            ch.port2.postMessage(0);
          });
        };
        const input = () => {
          if (cur && Number.isNaN(cur.inEnd)) cur.inEnd = performance.now();
        };
        window.addEventListener('keydown', down, true);
        window.addEventListener('input', input);
        w.__kwStop = () => {
          window.removeEventListener('keydown', down, true);
          window.removeEventListener('input', input);
        };
      });
      await page.keyboard.type('warm up ', { delay: 25 });
      await page.evaluate(() => ((window as unknown as { __kw: unknown[] }).__kw = []));
      await page.keyboard.type(text, { delay: 25 });
      await page.waitForTimeout(100);
      return page.evaluate(() => {
        const w = window as unknown as { __kw: { k: number; inEnd: number; raf: number; done: number }[]; __kwStop: () => void };
        w.__kwStop();
        const ok = w.__kw.filter((s) => Number.isFinite(s.inEnd + s.raf + s.done));
        return { work: ok.map((s) => s.inEnd - s.k + (s.done - s.raf)), raw: ok.map((s) => s.done - s.k) };
      });
    }
    const p = (v: number[], q: number) => [...v].sort((a, b) => a - b)[Math.max(0, Math.ceil((q / 100) * v.length) - 1)];

    test('input → frame p95 over 30 characters in a comment-text', async ({ page }, testInfo) => {
      const { u, kb } = await openLongNight(page);
      const TEXT = 'abcdefghij klmnopqrst uvwxyz 0123'.slice(0, 30);
      await page.evaluate(() => {
        const t = document.createElement('textarea');
        t.id = 'perf-bare-textarea';
        t.style.cssText = 'position:fixed;left:8px;bottom:8px;z-index:9999;width:120px;height:24px';
        document.body.appendChild(t);
      });
      await page.locator('#perf-bare-textarea').click();
      const bare = await textareaWork(page, TEXT);
      await page.locator('#perf-bare-textarea').evaluate((el) => el.remove());
      await u.editor.focus();
      await notesSettled(page);
      const id = await page.locator('[data-testid="comment-note"]:visible').first().getAttribute('data-note-id');
      const box = page.locator(`[data-note-id="${id}"] [data-testid="comment-text"]`);
      await box.click();
      await expect(box).toBeFocused();
      await page.waitForTimeout(300);
      const note = await textareaWork(page, TEXT);
      const summary =
        `comment-text: input→frame work over ${note.work.length} keys on ${kb.toFixed(0)} KB: p50 ${p(note.work, 50).toFixed(2)} ms, p95 ${p(note.work, 95).toFixed(2)} ms, max ${Math.max(...note.work).toFixed(2)} ms` +
        ` (keydown→frame with the pacing wait p50 ${p(note.raw, 50).toFixed(2)}, p95 ${p(note.raw, 95).toFixed(2)}; the bare textarea control: work p95 ${p(bare.work, 95).toFixed(2)}, keydown→frame p95 ${p(bare.raw, 95).toFixed(2)})`;
      console.log(summary);
      testInfo.annotations.push({ type: 'perf', description: summary });
      await testInfo.attach('keystroke-latency-comment-text.json', { body: JSON.stringify({ note, bare }, null, 2), contentType: 'application/json' });
      expect(note.work.length).toBeGreaterThanOrEqual(TEXT.length * 0.9);
      expect(p(note.work, 95), summary).toBeLessThan(16);
      await expect(box).toBeFocused();
      expect(await box.inputValue()).toContain('abcdefghij klmnopqrst uvwxyz 0');
    });
  });
});

test.describe('M6b #9: the revised 60 KB scene', () => {
  for (const marks of ['active-line', 'never'] as const) {
    test.describe(`marks ${marks}`, () => {
      test.use({ mockConfig: { seed: 'perf-revised', settings: { paragraphStyle: 'book', formattingMarks: marks, hintsSeen: ['bubble'] } } });

      test(`keydown → frame with ~hundreds of marks and answers landing during the run, book, ${marks}`, async ({ page }, testInfo) => {
        const kb = await openPerfScene(page);
        const u = ui(page);
        await expect(u.cmEditor).toHaveAttribute('data-paragraphs', 'book');
        await expect(page.locator(`.cm-editor[data-marks="${marks}"]`)).toHaveCount(1);
        await expect(u.revision.marks.first()).toBeAttached();
        const asked = (await mock.revisionMarksCalls(page)).at(-1)!;
        expect(asked.body.length).toBeGreaterThan(58_000);
        const total = await page.evaluate(async () => {
          const { revisionRanges } = await import('/src/lib/editor/extensions/revision.ts');
          const el = document.querySelector('[data-testid="editor-host"] .cm-content') as (HTMLElement & { cmTile?: { root?: { view?: { state: never } } } }) | null;
          return revisionRanges(el!.cmTile!.root!.view!.state).length;
        });
        expect(total, 'marks in the scene').toBeGreaterThan(200);
        await page.keyboard.type('Kai ');
        await expect(u.codexCard).toBeVisible();
        await page.waitForTimeout(600);
        await page.evaluate(async () => {
          const { frameProbe } = await import('/src/lib/editor/perf.ts');
          frameProbe.clear();
          (window as unknown as { __stopProbe: () => void }).__stopProbe = frameProbe.start();
          performance.clearMeasures('kalem:revision-apply');
        });
        const calls0 = (await mock.revisionMarksCalls(page)).length;
        await page.keyboard.type('warm up ', { delay: 20 });
        await page.waitForTimeout(600);
        await page.evaluate(async () => {
          const { frameProbe } = await import('/src/lib/editor/perf.ts');
          frameProbe.clear();
          performance.clearMeasures('kalem:revision-apply');
        });
        const burst = 'Kai menulis surat. The lantern swung. ';
        const BURSTS = 8;
        for (let i = 0; i < BURSTS; i++) {
          await page.keyboard.type(burst.slice(0, 26), { delay: 25 });
          await page.waitForTimeout(550);
        }
        const stats = await page.evaluate(async () => {
          const { frameProbe } = await import('/src/lib/editor/perf.ts');
          (window as unknown as { __stopProbe: () => void }).__stopProbe();
          const apply = performance.getEntriesByName('kalem:revision-apply').map((e) => e.duration);
          return { ...frameProbe.stats(), samples: frameProbe.samples, apply };
        });
        const sorted = [...stats.apply].sort((a, b) => a - b);
        const applyP95 = sorted[Math.max(0, Math.ceil(sorted.length * 0.95) - 1)] ?? NaN;
        const summary =
          `revised-${marks}: keydown→frame over ${stats.n} keys on ${kb.toFixed(0)} KB with ${total} marks: p50 ${stats.p50.toFixed(2)} ms, p95 ${stats.p95.toFixed(2)} ms, max ${stats.max.toFixed(2)} ms; ` +
          `applying ${stats.apply.length} answers: p95 ${applyP95.toFixed(2)} ms, max ${(sorted.at(-1) ?? NaN).toFixed(2)} ms`;
        console.log(summary);
        testInfo.annotations.push({ type: 'perf', description: summary });
        await testInfo.attach(`keystroke-latency-revised-${marks}.json`, { body: JSON.stringify(stats, null, 2), contentType: 'application/json' });
        const frameVerdict = judgeLatency(`revised-${marks}`, [stats.samples], KEYS_BUDGET, `on ${kb.toFixed(0)} KB with ${total} marks`);
        console.log(frameVerdict.summary);
        expect(stats.n).toBeGreaterThanOrEqual(BURSTS * 26 * 0.9);
        expect((await mock.revisionMarksCalls(page)).length - calls0, 'an answer between the bursts').toBeGreaterThanOrEqual(BURSTS - 1);
        expect(stats.apply.length, 'the answers were applied while measuring').toBeGreaterThanOrEqual(BURSTS - 1);
        expectLatency(frameVerdict, KEYS_BUDGET, 'key');
        expect(applyP95, summary).toBeLessThanOrEqual(8);
        await expect(u.revision.marks.first(), 'the marks showed all along').toBeAttached();
      });
    });
  }
});

test.describe('M7b #27: the 60 KB scene with 100 lore entries, half of them unlinked', () => {
  test.use({ mockConfig: { seed: 'perf-lore', settings: { paragraphStyle: 'book', hintsSeen: ['bubble'] } } });

  async function loreScene(page: Page) {
    const kb = await openPerfScene(page, PERF_CODEX_SIZE + PERF_LORE_COUNT);
    const entries = await mock.codex(page);
    const lore = entries.filter((e) => e.kind === 'lore');
    expect(lore).toHaveLength(PERF_LORE_COUNT);
    expect(lore.filter((e) => !e.link)).toHaveLength(PERF_LORE_COUNT / 2);
    const marks = page.locator('[data-testid="editor-host"] .cm-codex-mention[data-kind="lore"]');
    await expect.poll(() => marks.count()).toBeGreaterThan(5);
    const unlinked = new Set(lore.filter((e) => !e.link).map((e) => e.id));
    const ids = await marks.evaluateAll((els) => els.map((e) => e.getAttribute('data-entry-id')));
    expect(ids.filter((id) => id && unlinked.has(id))).toEqual([]);
    return kb;
  }

  test('keydown → frame in the write view', async ({ page }, testInfo) => {
    const kb = await loreScene(page);
    const u = ui(page);
    await page.keyboard.type('Kai ');
    await expect(u.codexCard).toBeVisible();
    await page.waitForTimeout(400);
    await measure(page, testInfo, 'write-lore', kb);
  });

  test('keydown → frame in focus mode', async ({ page }, testInfo) => {
    const kb = await loreScene(page);
    await page.keyboard.press('Control+Period');
    await expect(ui(page).app).toHaveAttribute('data-focus', 'true');
    await expect(page.locator('.cm-focus-dim').first()).toBeAttached();
    await page.waitForTimeout(600);
    await measure(page, testInfo, 'focus-lore', kb);
  });

  test('click → its first line painted, marked, ≤ 150 ms (p95 of 10)', async ({ page }, testInfo) => {
    const u = await openSample(page);
    const times: number[] = [];
    for (let i = 0; i < 10; i++) {
      await openScene(page, 'Platform at Dusk');
      await page.evaluate(() => {
        (window as unknown as { __switchMs: Promise<number> }).__switchMs = new Promise<number>((done) => {
          addEventListener(
            'pointerdown',
            () => {
              const t0 = performance.now();
              const tick = () => {
                const first = document.querySelector('[data-testid="editor-host"] .cm-line');
                const marked = document.querySelector('[data-testid="editor-host"] .cm-codex-mention');
                if (first?.textContent?.startsWith('The ferry groaned') && marked) done(performance.now() - t0);
                else requestAnimationFrame(tick);
              };
              requestAnimationFrame(tick);
            },
            { capture: true, once: true },
          );
        });
      });
      await u.node(PERF_DOC_TITLE).click();
      times.push(await page.evaluate(() => (window as unknown as { __switchMs: Promise<number> }).__switchMs));
      await expect(u.sceneTitle).toHaveText(PERF_DOC_TITLE);
    }
    const sorted = [...times].sort((a, b) => a - b);
    const p95 = sorted[Math.ceil(sorted.length * 0.95) - 1];
    const summary = `lore switch: 10 switches to the 60 KB scene (300 entries, 100 lore), click → first line painted and marked p50 ${sorted[4].toFixed(0)} ms, p95 ${p95.toFixed(0)} ms (budget 150)`;
    console.log(summary);
    testInfo.annotations.push({ type: 'perf', description: summary });
    expect(p95, summary).toBeLessThanOrEqual(150);
  });
});

test.describe('a 300 KB scene (no contract budget: a cliff guardrail)', () => {
  test.use({ mockConfig: { seed: 'perf-large', settings: { paragraphStyle: 'book' } } });

  test('keydown → frame on Long Draft (300 KB), book', async ({ page }, testInfo) => {
    const kb = await openPerfScene(page, PERF_CODEX_SIZE, PERF_LARGE_TITLE, 290, false);
    await measure(page, testInfo, 'write-300kb', kb, undefined, LARGE_BUDGET);
  });
});
