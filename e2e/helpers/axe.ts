import AxeBuilder from '@axe-core/playwright';
import type { Page } from '@playwright/test';

import { settled } from './ui';

export async function axe(page: Page, include?: string): Promise<string[]> {
  await settled(page);
  let b = new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']);
  if (include) b = b.include(include);
  const res = await b.analyze();
  return res.violations.flatMap((v) => v.nodes.map((n) => `${v.id}: ${n.target.join(' ')} (${n.failureSummary?.split('\n')[1]?.trim() ?? ''})`));
}

export interface ContrastScan {
  violations: string[];
  incomplete: string[];
  chromeIncomplete: string[];
  passes: number;
}

export async function contrastScan(page: Page, include: string): Promise<ContrastScan> {
  const res = await new AxeBuilder({ page }).withRules(['color-contrast']).include(include).analyze();
  type Node = (typeof res.violations)[number]['nodes'][number];
  const nodes = (list: typeof res.violations) => list.flatMap((v) => v.nodes);
  const keys = (n: Node) => [...n.any, ...n.all, ...n.none].map((c) => (c.data as { messageKey?: string } | null)?.messageKey ?? c.message);
  const why = (n: Node) => `${n.target.join(' ')} (${keys(n).join(', ')})`;
  const topLayerFalsePositive = await page.evaluate(
    (list) =>
      list.map(({ target, obscured }) => {
        const el = document.querySelector(target);
        if (!obscured || !el?.closest('[popover]:popover-open')) return false;
        const r = el.getBoundingClientRect();
        const pts = [
          [r.left + r.width / 2, r.top + r.height / 2],
          [r.left + 1, r.top + 1],
          [r.right - 1, r.top + 1],
          [r.left + 1, r.bottom - 1],
          [r.right - 1, r.bottom - 1],
        ];
        const row = el.closest('[role="option"]') ?? el.parentElement;
        return pts.every(([x, y]) => {
          const hit = document.elementFromPoint(x, y);
          return !!hit && (el.contains(hit) || (!!row && row.contains(hit) && hit.contains(el)));
        });
      }),
    nodes(res.incomplete).map((n) => ({ target: n.target.join(' '), obscured: keys(n).every((k) => k === 'elmPartiallyObscured') })),
  );
  const unmeasured = nodes(res.incomplete).filter((_, i) => !topLayerFalsePositive[i]);
  const onChrome = await page.evaluate(
    (targets) => targets.map((t) => !!document.querySelector(t)?.closest('[data-chrome]')),
    unmeasured.map((n) => n.target.join(' ')),
  );
  return {
    violations: nodes(res.violations).map(why),
    incomplete: unmeasured.map(why),
    chromeIncomplete: unmeasured.filter((_, i) => onChrome[i]).map(why),
    passes: nodes(res.passes).length,
  };
}

export async function solidGround(page: Page, ground: string): Promise<() => Promise<void>> {
  const tag = await page.addStyleTag({
    content:
      `#mock-desktop{display:none!important}` +
      `html[data-glass='on']{background:${ground}!important}` +
      `html[data-glass='on'] body :not([data-chrome],[data-chrome] *){background-image:none!important}` +
      `html[data-glass='on'] .glow::before{display:none!important}`,
  });
  return async () => {
    await tag.evaluate((el) => (el as unknown as HTMLElement).remove());
  };
}

const GLASS_GROUNDS = ['#000000', '#ffffff'] as const;

export async function axeOnGlass(page: Page, include: string): Promise<string[]> {
  const out: string[] = [];
  for (const ground of GLASS_GROUNDS) {
    const undo = await solidGround(page, ground);
    try {
      out.push(...(await axe(page, include)).map((v) => `${ground} ${v}`));
      const c = await contrastScan(page, include);
      out.push(...c.chromeIncomplete.map((n) => `${ground} unmeasured: ${n}`));
      if (c.passes === 0 && c.violations.length === 0) out.push(`${ground} no text measured in ${include}`);
    } finally {
      await undo();
    }
  }
  return out;
}
