import { expect, type Locator, type Page } from '@playwright/test';

export type Want = string | { label: string };

const asLocator = (page: Page, target: string | Locator): Locator => (typeof target === 'string' ? page.getByTestId(target) : target);

const isNative = (trigger: Locator) => trigger.evaluate((el) => el.tagName === 'SELECT');

export async function listboxOf(page: Page, trigger: Locator): Promise<Locator> {
  const id = await trigger.getAttribute('aria-controls');
  if (!id) throw new Error('the select trigger has no aria-controls');
  return page.locator('#' + id.replace(/([^\w-])/g, '\\$1'));
}

async function openSelect(page: Page, target: string | Locator): Promise<Locator> {
  const trigger = asLocator(page, target);
  if (await isNative(trigger)) return trigger;
  if ((await trigger.getAttribute('aria-expanded')) !== 'true') await trigger.click();
  await expect(trigger).toHaveAttribute('aria-expanded', 'true');
  const box = await listboxOf(page, trigger);
  await expect(box).toBeVisible();
  return box;
}

export async function pickOption(page: Page, target: string | Locator, want: Want): Promise<void> {
  const trigger = asLocator(page, target);
  if (await isNative(trigger)) {
    await trigger.selectOption(typeof want === 'string' ? want : { label: want.label });
    return;
  }
  const box = await openSelect(page, trigger);
  const option = typeof want === 'string' ? box.locator(`[role="option"][data-value="${want.replace(/["\\]/g, '\\$&')}"]`) : box.getByRole('option', { name: want.label, exact: true });
  await option.click();
  await expect(box).toBeHidden();
}

export async function selectedValue(page: Page, target: string | Locator): Promise<string> {
  const trigger = asLocator(page, target);
  if (await isNative(trigger)) return trigger.inputValue();
  return (await trigger.getAttribute('data-value')) ?? '';
}

export interface OptionInfo {
  value: string;
  label: string;
  note: string;
  text: string;
  group: string | null;
  disabled: boolean;
  selected: boolean;
  depth: number;
}

export async function optionsOf(page: Page, target: string | Locator): Promise<OptionInfo[]> {
  const trigger = asLocator(page, target);
  if (await isNative(trigger)) {
    return trigger.evaluate((el) =>
      [...(el as HTMLSelectElement).options].map((o) => {
        const raw = (o.textContent ?? '').replace(/\u00a0/g, ' ');
        const text = raw.trim();
        return {
          value: o.value,
          label: text,
          note: '',
          text,
          group: o.parentElement instanceof HTMLOptGroupElement ? o.parentElement.label : null,
          disabled: o.disabled,
          selected: o.selected,
          depth: Math.floor((/^ */.exec(raw)![0].length) / 2),
        };
      }),
    );
  }
  const wasOpen = (await trigger.getAttribute('aria-expanded')) === 'true';
  const box = await openSelect(page, trigger);
  const out = await box.evaluate((lb) =>
    [...lb.querySelectorAll('[role="option"]')].map((o) => {
      const label = (o.querySelector('.lbl')?.textContent ?? o.textContent ?? '').trim();
      const note = (o.querySelector('.note')?.textContent ?? '').trim();
      const group = o.closest('[role="group"]');
      return {
        value: o.getAttribute('data-value') ?? '',
        label,
        note,
        text: (o.textContent ?? '').replace(/\s+/g, ' ').trim(),
        group: group ? (group.querySelector('[data-group-label]')?.textContent ?? group.getAttribute('aria-label') ?? '').trim() : null,
        disabled: o.getAttribute('aria-disabled') === 'true',
        selected: o.getAttribute('aria-selected') === 'true',
        depth: Number(getComputedStyle(o).getPropertyValue('--depth')) || 0,
      };
    }),
  );
  if (!wasOpen) {
    await trigger.press('Escape');
    await expect(box).toBeHidden();
  }
  return out;
}

export async function chosenText(page: Page, target: string | Locator): Promise<string> {
  const opts = await optionsOf(page, target);
  return opts.find((o) => o.selected)?.text ?? '';
}

export async function shownText(page: Page, target: string | Locator): Promise<string> {
  const trigger = asLocator(page, target);
  if (await isNative(trigger)) return trigger.evaluate((el) => ((el as HTMLSelectElement).selectedOptions[0]?.textContent ?? '').trim());
  return ((await trigger.textContent()) ?? '').trim();
}
