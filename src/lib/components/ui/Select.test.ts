import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { setLocale } from '../../i18n';
import Select from './Select.svelte';
import type { SelectOption, SelectProps } from './select';

const BAB: SelectOption[] = [
  { value: 'manuscript', label: 'Manuscript' },
  ...Array.from({ length: 12 }, (_, i) => ({ value: `bab-${i + 1}`, label: `Bab ${i + 1}`, group: 'Folders', depth: 1 })),
  { value: 'epilogue', label: 'Épilogue', group: 'Folders' },
  { value: 'ekor', label: 'Ekor', group: 'Folders' },
  { value: 'locked', label: 'Locked', disabled: true, group: 'Collections' },
  { value: 'last', label: 'Last', group: 'Collections', note: 'not installed' },
];

let onchange: ReturnType<typeof vi.fn<(v: string) => void>>;
let rerender: (props: Partial<SelectProps>) => Promise<void>;

const settle = async () => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
  await tick();
};

function setup(props: Partial<SelectProps> = {}) {
  onchange = vi.fn<(v: string) => void>();
  const r = render(Select, { props: { value: 'manuscript', options: BAB, onchange, testid: 'sel', label: 'Scope', ...props } });
  rerender = r.rerender;
  return screen.getByTestId('sel');
}

const trigger = () => screen.getByTestId('sel');
const listbox = () => screen.queryByTestId('sel-listbox');
const active = () => {
  const id = trigger().getAttribute('aria-activedescendant');
  return id ? document.getElementById(id)?.dataset.value : undefined;
};
async function key(k: string, init: KeyboardEventInit = {}) {
  const ev = new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...init });
  trigger().dispatchEvent(ev);
  await settle();
  return ev;
}
async function type(text: string) {
  for (const ch of text) await key(ch);
}

beforeEach(() => setLocale('en'));
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe('Select: the trigger', () => {
  it('is a combobox button named by its label, showing the chosen label and value', () => {
    const t = setup({ value: 'bab-2' });
    expect(t.tagName).toBe('BUTTON');
    expect(t.getAttribute('role')).toBe('combobox');
    expect(t.getAttribute('aria-haspopup')).toBe('listbox');
    expect(t.getAttribute('aria-expanded')).toBe('false');
    expect(t.getAttribute('aria-controls')).toMatch(/listbox$/);
    expect(t.getAttribute('aria-label')).toBe('Scope');
    expect(t.dataset.value).toBe('bab-2');
    expect(t.textContent?.trim()).toBe('Bab 2');
    expect(screen.getByRole('combobox', { name: 'Scope' })).toBe(t);
  });

  it('takes its name from labelledby over label', () => {
    const h = document.createElement('h3');
    h.id = 'what';
    h.textContent = 'What to compile';
    document.body.append(h);
    const t = setup({ labelledby: 'what' });
    expect(t.getAttribute('aria-labelledby')).toBe('what');
    expect(t.hasAttribute('aria-label')).toBe(false);
    expect(screen.getByRole('combobox', { name: 'What to compile' })).toBe(t);
    h.remove();
  });

  it('a disabled trigger never opens', async () => {
    setup({ disabled: true });
    await key('ArrowDown');
    await fireEvent.click(trigger());
    expect(listbox()).toBeNull();
  });
});

describe('Select: opening', () => {
  for (const [k, init] of [
    ['Enter', {}],
    [' ', {}],
    ['ArrowDown', {}],
    ['ArrowUp', {}],
    ['ArrowDown', { altKey: true }],
  ] as const) {
    it(`${init && 'altKey' in init ? 'Alt+' : ''}${k === ' ' ? 'Space' : k} opens on the chosen option`, async () => {
      setup({ value: 'bab-3' });
      const ev = await key(k, init);
      expect(ev.defaultPrevented).toBe(true);
      expect(trigger().getAttribute('aria-expanded')).toBe('true');
      expect(listbox()).not.toBeNull();
      expect(active()).toBe('bab-3');
    });
  }

  it('Home and End open on the first and last enabled options', async () => {
    setup({ value: 'bab-3' });
    await key('Home');
    expect(active()).toBe('manuscript');
    await key('Escape');
    await key('End');
    expect(active()).toBe('last');
  });

  it('a letter opens and jumps there', async () => {
    setup();
    await key('e');
    expect(listbox()).not.toBeNull();
    expect(active()).toBe('epilogue');
  });

  it('a click opens and a second click closes with no change', async () => {
    setup();
    await fireEvent.click(trigger());
    expect(listbox()).not.toBeNull();
    await fireEvent.click(trigger());
    expect(listbox()).toBeNull();
    expect(onchange).not.toHaveBeenCalled();
  });

  it('Space keyup is cancelled (a button would click again)', async () => {
    setup();
    const up = new KeyboardEvent('keyup', { key: ' ', bubbles: true, cancelable: true });
    trigger().dispatchEvent(up);
    expect(up.defaultPrevented).toBe(true);
  });
});

describe('Select: the listbox', () => {
  it('lists options with testids, groups with labelled headings, notes and depth', async () => {
    setup();
    await key('ArrowDown');
    const lb = listbox()!;
    expect(lb.getAttribute('role')).toBe('listbox');
    expect(lb.dataset.chrome).toBe('popover');
    expect(lb.id).toBe(trigger().getAttribute('aria-controls'));
    const opts = screen.getAllByTestId('sel-option');
    expect(opts.map((o) => o.dataset.value)).toEqual(BAB.map((o) => o.value));
    expect(opts.every((o) => o.getAttribute('role') === 'option')).toBe(true);
    expect(opts[0].getAttribute('aria-selected')).toBe('true');
    expect(opts[1].getAttribute('aria-selected')).toBe('false');
    expect(opts.find((o) => o.dataset.value === 'locked')!.getAttribute('aria-disabled')).toBe('true');
    expect(opts.at(-1)!.textContent).toContain('not installed');
    expect(opts[1].style.getPropertyValue('--depth')).toBe('1');
    const groups = lb.querySelectorAll('[role="group"]');
    expect([...groups].map((g) => document.getElementById(g.getAttribute('aria-labelledby')!)?.textContent)).toEqual(['Folders', 'Collections']);
  });

  it('says so when there are no options', async () => {
    setup({ options: [], value: '' });
    await key('Enter');
    expect(listbox()!.textContent).toContain('No choices');
  });

  it('draws swatch chips from the option colours only', async () => {
    setup({ options: [{ value: 'paper', label: 'Paper', swatch: ['rgb(1 2 3)', 'rgb(4 5 6)'] }], value: 'paper' });
    expect(trigger().querySelectorAll('.sw i')).toHaveLength(2);
    await key('Enter');
    const chips = [...screen.getByTestId('sel-option').querySelectorAll<HTMLElement>('.sw i')];
    expect(chips.map((c) => c.style.background)).toEqual(['rgb(1, 2, 3)', 'rgb(4, 5, 6)']);
  });

  it('aria-activedescendant is set only while open', async () => {
    setup();
    expect(trigger().hasAttribute('aria-activedescendant')).toBe(false);
    await key('ArrowDown');
    expect(trigger().getAttribute('aria-activedescendant')).toBeTruthy();
    await key('Escape');
    expect(trigger().hasAttribute('aria-activedescendant')).toBe(false);
  });

  it('a mousedown inside keeps the focus on the trigger', async () => {
    setup();
    trigger().focus();
    await key('ArrowDown');
    const opt = screen.getAllByTestId('sel-option')[2];
    const down = new MouseEvent('mousedown', { bubbles: true, cancelable: true });
    opt.dispatchEvent(down);
    expect(down.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(trigger());
  });
});

describe('Select: moving', () => {
  it('↑/↓ move without wrapping and skip disabled options', async () => {
    setup({ value: 'ekor' });
    await key('ArrowDown');
    expect(active()).toBe('ekor');
    await key('ArrowDown');
    expect(active()).toBe('last');
    await key('ArrowDown');
    expect(active()).toBe('last');
    await key('ArrowUp');
    expect(active()).toBe('ekor');
    await key('Home');
    await key('ArrowUp');
    expect(active()).toBe('manuscript');
  });

  it('PageDown / PageUp move ten, clamped at the ends', async () => {
    setup();
    await key('ArrowDown');
    await key('PageDown');
    expect(active()).toBe('bab-10');
    await key('PageDown');
    expect(active()).toBe('last');
    await key('PageUp');
    expect(active()).toBe('bab-6');
    await key('PageUp');
    expect(active()).toBe('manuscript');
  });

  it('hovering an option makes it active', async () => {
    setup();
    await key('ArrowDown');
    await fireEvent.pointerMove(screen.getAllByTestId('sel-option')[4]);
    expect(active()).toBe('bab-4');
  });
});

describe('Select: type-ahead', () => {
  it('"bab 2" finds Bab 2 (Space joins the typed text)', async () => {
    setup();
    await type('bab 2');
    expect(active()).toBe('bab-2');
    expect(listbox()).not.toBeNull();
  });

  it('the same letter again cycles', async () => {
    setup();
    await type('b');
    expect(active()).toBe('bab-1');
    await type('b');
    expect(active()).toBe('bab-2');
    await type('b');
    expect(active()).toBe('bab-3');
  });

  it('ignores accents and case: e finds Épilogue, then Ekor', async () => {
    setup();
    await type('e');
    expect(active()).toBe('epilogue');
    await type('e');
    expect(active()).toBe('ekor');
    await type('E');
    expect(active()).toBe('epilogue');
  });

  it('a pause over 500 ms starts again', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    setup();
    await type('b');
    expect(active()).toBe('bab-1');
    vi.advanceTimersByTime(600);
    await type('e');
    expect(active()).toBe('epilogue');
    vi.advanceTimersByTime(200);
    await type('p');
    expect(active()).toBe('epilogue');
  });

  it('skips disabled options', async () => {
    setup();
    await type('l');
    expect(active()).toBe('last');
    await type('o');
    expect(active()).toBe('last');
  });
});

describe('Select: choosing', () => {
  it('Enter chooses the active option and closes', async () => {
    setup();
    await key('ArrowDown');
    await key('ArrowDown');
    await key('Enter');
    expect(onchange).toHaveBeenCalledExactlyOnceWith('bab-1');
    expect(listbox()).toBeNull();
    expect(trigger().getAttribute('aria-expanded')).toBe('false');
  });

  it('Space chooses when nothing is being typed', async () => {
    setup();
    await key(' ');
    await key('End');
    await key(' ');
    expect(onchange).toHaveBeenCalledExactlyOnceWith('last');
  });

  it('Space chooses again once the type-ahead has expired', async () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    setup();
    await key(' ');
    await type('e');
    expect(active()).toBe('epilogue');
    vi.advanceTimersByTime(600);
    await key(' ');
    expect(onchange).toHaveBeenCalledExactlyOnceWith('epilogue');
    expect(listbox()).toBeNull();
    await key(' ');
    await type('l');
    vi.advanceTimersByTime(1200);
    await key(' ');
    expect(onchange).toHaveBeenLastCalledWith('last');
  });

  it('a click on an option chooses it; a disabled one does nothing', async () => {
    setup();
    await fireEvent.click(trigger());
    await fireEvent.click(screen.getAllByTestId('sel-option').find((o) => o.dataset.value === 'locked')!);
    expect(listbox()).not.toBeNull();
    await fireEvent.click(screen.getAllByTestId('sel-option')[3]);
    expect(onchange).toHaveBeenCalledExactlyOnceWith('bab-3');
    expect(listbox()).toBeNull();
  });

  it('Tab chooses the active option, closes and lets focus move on', async () => {
    setup();
    await key('ArrowDown');
    await key('ArrowDown');
    const ev = await key('Tab');
    expect(ev.defaultPrevented).toBe(false);
    expect(onchange).toHaveBeenCalledExactlyOnceWith('bab-1');
    expect(listbox()).toBeNull();
  });

  it('choosing the current value calls nothing', async () => {
    setup({ value: 'bab-4' });
    await key('Enter');
    await key('Enter');
    expect(onchange).not.toHaveBeenCalled();
    expect(listbox()).toBeNull();
  });

  it('calls onchange once per new value and follows the value prop', async () => {
    setup();
    await key('ArrowDown');
    await key('ArrowDown');
    await key('Enter');
    await rerender({ value: 'bab-1' });
    expect(trigger().textContent?.trim()).toBe('Bab 1');
    expect(trigger().dataset.value).toBe('bab-1');
    await key('Enter');
    await key('Enter');
    expect(onchange).toHaveBeenCalledTimes(1);
  });
});

describe('Select: closing without a change', () => {
  it('Esc closes, stops there (a sheet stays open) and changes nothing', async () => {
    setup();
    const outer = vi.fn();
    window.addEventListener('keydown', outer);
    await key('ArrowDown');
    await key('ArrowDown');
    outer.mockClear();
    const ev = await key('Escape');
    expect(ev.defaultPrevented).toBe(true);
    expect(outer).not.toHaveBeenCalled();
    expect(listbox()).toBeNull();
    expect(onchange).not.toHaveBeenCalled();
    await key('Escape');
    expect(outer).toHaveBeenCalledTimes(1);
    window.removeEventListener('keydown', outer);
  });

  it('a pointerdown outside closes with no change', async () => {
    setup();
    await key('ArrowDown');
    await key('ArrowDown');
    await fireEvent.pointerDown(document.body);
    await settle();
    expect(listbox()).toBeNull();
    expect(onchange).not.toHaveBeenCalled();
  });

  it('blur closes', async () => {
    setup();
    await key('ArrowDown');
    await fireEvent.blur(trigger());
    expect(listbox()).toBeNull();
  });
});

describe('Select: the caller first', () => {
  it('a caller keydown that prevents default stops Select', async () => {
    const onkeydown = vi.fn((e: KeyboardEvent) => {
      if (e.key === 'Enter') e.preventDefault();
    });
    setup({ onkeydown });
    await key('Enter');
    expect(onkeydown).toHaveBeenCalledTimes(1);
    expect(listbox()).toBeNull();
    await key('ArrowDown');
    expect(listbox()).not.toBeNull();
  });
});

describe('Select: everywhere', () => {
  it('no native <select> is left in src', () => {
    const root = join(__dirname, '../../..');
    const hits: string[] = [];
    const walk = (dir: string) => {
      for (const name of readdirSync(dir)) {
        const p = join(dir, name);
        if (statSync(p).isDirectory()) walk(p);
        else if (name.endsWith('.svelte') && /<select[\s>]/.test(readFileSync(p, 'utf8'))) hits.push(p.slice(root.length + 1));
      }
    };
    walk(root);
    expect(hits).toEqual([]);
  });
});
