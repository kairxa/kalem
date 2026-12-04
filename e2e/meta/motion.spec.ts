import type { Page } from '@playwright/test';

import { expect, test } from '../fixtures';
import { frameStrip } from '../helpers/frameStrip';
import { gotoWelcome, openSample, openScene } from '../helpers/ui';

function changeAndRead(page: Page, css: string, pseudo: string | null): Promise<string> {
  return page.evaluate(
    ([css, pseudo]) => {
      const cls = `mp${document.querySelectorAll('[data-motion-probe]').length}`;
      const style = document.createElement('style');
      style.textContent = css.replaceAll('.X', `.${cls}`);
      document.head.append(style);
      const el = document.createElement('div');
      el.className = cls;
      el.dataset.motionProbe = '';
      el.textContent = 'motion probe';
      document.body.append(el);
      void getComputedStyle(el, pseudo).opacity;
      el.classList.add('go');
      return getComputedStyle(el, pseudo).opacity;
    },
    [css, pseudo] as const,
  );
}

const CSS_CASES = [
  ['a transition', '.X { opacity: 0; transition: opacity 0.4s linear } .X.go { opacity: 1 }', null],
  ['a delayed transition', '.X { opacity: 0; transition: opacity 0.3s linear 0.2s } .X.go { opacity: 1 }', null],
  ['a transition on ::after', ".X::after { content: 'a'; opacity: 0; transition: opacity 0.4s linear } .X.go::after { opacity: 1 }", '::after'],
  ['a CSS animation', '@keyframes mp-in { from { opacity: 0 } } .X.go { animation: mp-in 0.5s linear }', null],
] as const;

function animateAndRead(page: Page): Promise<{ atOnce: string; handled: boolean }> {
  return page.evaluate(async () => {
    const el = document.body.appendChild(document.createElement('div'));
    let handled = false;
    const a = el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 500, fill: 'forwards' });
    a.onfinish = () => (handled = true);
    const atOnce = getComputedStyle(el).opacity;
    await Promise.resolve();
    await Promise.resolve();
    return { atOnce, handled };
  });
}

async function viewSwitchFirstFrames(page: Page): Promise<{ board: string; outliner: string; boardLeft: number }> {
  await openSample(page);
  await page.evaluate(() => {
    const seen: Record<string, string | number> = {};
    (window as unknown as { __mpSeen: typeof seen }).__mpSeen = seen;
    new MutationObserver(() => {
      for (const id of ['corkboard', 'outliner']) {
        const el = document.querySelector(`[data-testid="${id}"]`);
        if (el && !(id in seen)) {
          seen[id] = 'pending';
          requestAnimationFrame(() => {
            seen[id] = getComputedStyle(el).opacity;
            if (id === 'outliner') seen.boardLeft = document.querySelectorAll('[data-testid="corkboard"]').length;
          });
        }
      }
    }).observe(document.body, { childList: true, subtree: true });
  });
  const seen = () => page.evaluate(() => (window as unknown as { __mpSeen: Record<string, string | number> }).__mpSeen);
  await page.keyboard.press('Control+2');
  await expect.poll(async () => (await seen()).corkboard ?? 'pending').not.toBe('pending');
  await page.keyboard.press('Control+3');
  await expect.poll(async () => (await seen()).outliner ?? 'pending').not.toBe('pending');
  const s = await seen();
  return { board: String(s.corkboard), outliner: String(s.outliner), boardLeft: Number(s.boardLeft) };
}

test.describe('motion off (the default)', () => {
  test('transitions (delayed and on ::after too) and CSS animations end before anything reads them', async ({ page }) => {
    await gotoWelcome(page);
    expect(await page.evaluate(() => window.__kalemMotion)).toBe('off');
    for (const [what, css, pseudo] of CSS_CASES) expect(await changeAndRead(page, css, pseudo), what).toBe('1');
  });

  test('Element.animate: a finite one ends at once and its onfinish runs before the next frame', async ({ page }) => {
    await gotoWelcome(page);
    expect(await animateAndRead(page)).toEqual({ atOnce: '1', handled: true });
  });

  test("Svelte's view fade: the first frame shows the new view whole and the old one gone", async ({ page }) => {
    expect(await viewSwitchFirstFrames(page)).toEqual({ board: '1', outliner: '1', boardLeft: 0 });
  });

  test('the infinite animations keep running: the caret blinks, an infinite Element.animate runs', async ({ page }) => {
    await openSample(page);
    await openScene(page, 'Platform at Dusk');
    await page.locator('[data-testid="editor-host"] .cm-content').click();
    await expect
      .poll(() => page.evaluate(() => document.querySelector('.cm-cursorLayer')?.getAnimations().map((a) => [a.playState, a.effect?.getComputedTiming().duration, a.effect?.getComputedTiming().iterations]) ?? []))
      .toContainEqual(['running', 1200, Infinity]);
    const inf = await page.evaluate(async () => {
      const a = document.body.appendChild(document.createElement('div')).animate([{ opacity: 1 }, { opacity: 0.5 }], { duration: 500, iterations: Infinity });
      await new Promise((r) => setTimeout(r, 50));
      return [a.playState, a.effect?.getComputedTiming().duration];
    });
    expect(inf).toEqual(['running', 500]);
  });

  test("frameStrip refuses to run: a motion test that didn't opt in fails instead of passing on a still page", async ({ page }, testInfo) => {
    await gotoWelcome(page);
    await expect(frameStrip(page, testInfo, 'nothing', async () => {})).rejects.toThrow(/motion: 'on'/);
  });
});

test.describe('motion on (the control)', () => {
  test.use({ motion: 'on' });

  test('the same reads see each motion part-way', async ({ page }) => {
    await gotoWelcome(page);
    expect(await page.evaluate(() => window.__kalemMotion)).toBeUndefined();
    for (const [what, css, pseudo] of CSS_CASES) expect(await changeAndRead(page, css, pseudo), what).toBe('0');
    expect(await animateAndRead(page)).toEqual({ atOnce: '0', handled: false });
  });

  test("Svelte's view fade: the first frame shows the new view transparent and the old one still there", async ({ page }) => {
    expect(await viewSwitchFirstFrames(page)).toEqual({ board: '0', outliner: '0', boardLeft: 1 });
  });
});
