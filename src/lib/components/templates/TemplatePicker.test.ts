import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/svelte';
import { flushSync, tick } from 'svelte';
import '../../test/dom';
import { setLocale } from '../../i18n';
import { ipc, type TemplateInfo } from '../../ipc';
import { ui } from '../../stores/ui.svelte';
import TemplatePicker from './TemplatePicker.svelte';

const settle = async () => {
  for (let i = 0; i < 6; i++) await Promise.resolve();
  await tick();
};

afterEach(() => {
  cleanup();
  ui.reset();
  setLocale('en');
  vi.restoreAllMocks();
});

describe('TemplatePicker', () => {
  it('focuses Close immediately on mount while templatesList is pending and ignores stale responses after close/reopen', async () => {
    const pending: ((list: TemplateInfo[]) => void)[] = [];
    vi.spyOn(ipc, 'templatesList').mockImplementation(
      () =>
        new Promise<TemplateInfo[]>((resolve) => {
          pending.push(resolve);
        }),
    );

    render(TemplatePicker);
    ui.templatePicker = { for: 'scene', parent: 'ch1' };
    flushSync();

    const closeBtn = screen.getByTestId('template-picker-close');
    expect(document.activeElement).toBe(closeBtn);
    expect(pending).toHaveLength(1);

    ui.templatePicker = null;
    flushSync();
    ui.templatePicker = { for: 'scene', parent: 'ch1' };
    flushSync();
    expect(pending).toHaveLength(2);

    pending[0]([{ id: 'stale', title: 'Stale Scene', for: 'scene', builtin: false, headings: [], fields: [] }]);
    await settle();
    expect(screen.queryByText('Stale Scene')).toBeNull();

    pending[1]([{ id: 'fresh', title: 'Fresh Scene', for: 'scene', builtin: false, headings: ['{{title}}'], fields: [] }]);
    await settle();
    expect(screen.getByText('Fresh Scene')).toBeTruthy();
  });

  it('renders {{title}} as Entry title for Codex templates and Scene title for scene templates in EN and ID', async () => {
    vi.spyOn(ipc, 'templatesList').mockResolvedValue([
      { id: 'scene-1', title: 'Night Scene', for: 'scene', builtin: false, headings: ['{{title}}', 'Beats'], fields: [] },
      { id: 'char-1', title: 'Character', for: 'character', builtin: true, headings: ['{{title}}', 'Notes'], fields: [] },
    ]);

    render(TemplatePicker);
    ui.templatePicker = { for: 'scene', parent: 'ch1' };
    await vi.waitFor(() => expect(screen.getByText('Night Scene')).toBeTruthy());
    expect(screen.getByTestId('template-option').textContent).toContain('Scene title');

    setLocale('id');
    await settle();
    expect(screen.getByTestId('template-option').textContent).toContain('Judul adegan');

    setLocale('en');
    ui.templatePicker = { for: 'entry', kind: 'character' };
    await vi.waitFor(() => expect(screen.getByText('Character')).toBeTruthy());
    expect(screen.getByTestId('template-option').textContent).toContain('Entry title');
    expect(screen.getByTestId('template-option').textContent).not.toContain('Scene title');

    setLocale('id');
    await settle();
    expect(screen.getByTestId('template-option').textContent).toContain('Judul entri');
  });
});
