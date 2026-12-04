import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';

import { open, save } from './dialog';

beforeEach(() => {
  window.__kalemIpcLog = [];
  vi.spyOn(console, 'debug').mockImplementation(() => {});
});

afterEach(() => {
  clearMocks();
  vi.restoreAllMocks();
});

describe('dialog helper', () => {
  it('shows the pointer, then opens the dialog and returns its answer', async () => {
    const seen: string[] = [];
    mockIPC((cmd) => {
      seen.push(cmd);
      return cmd === 'plugin:dialog|open' ? '/home/sora/novels' : null;
    });
    expect(await open({ directory: true, multiple: false, title: 'Pick' })).toBe('/home/sora/novels');
    expect(seen).toEqual(['pointer_show', 'plugin:dialog|open']);
  });

  it('does the same before a save dialog', async () => {
    const seen: string[] = [];
    mockIPC((cmd, args) => {
      seen.push(cmd);
      return cmd === 'plugin:dialog|save' ? ((args as { options: { defaultPath: string } }).options.defaultPath ?? null) : null;
    });
    expect(await save({ defaultPath: '/tmp/book.pdf' })).toBe('/tmp/book.pdf');
    expect(seen).toEqual(['pointer_show', 'plugin:dialog|save']);
  });

  it('a nudge that fails is logged and the dialog still opens', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    const seen: string[] = [];
    mockIPC((cmd) => {
      seen.push(cmd);
      if (cmd === 'pointer_show') throw { kind: 'internal', message: 'no input desktop' };
      return ['/a.md', '/b.md'];
    });
    expect(await open({ multiple: true })).toEqual(['/a.md', '/b.md']);
    expect(seen).toEqual(['pointer_show', 'plugin:dialog|open']);
    expect(warn).toHaveBeenCalled();
  });
});

describe('guard', () => {
  const root = resolve(__dirname, '../../..');
  const helper = 'src/lib/ipc/dialog.ts';
  const PLUGIN = /['"]@tauri-apps\/plugin-dialog['"]/;

  function files(dir: string): string[] {
    return readdirSync(dir).flatMap((name) => {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) return name === 'node_modules' || name === 'types' ? [] : files(path);
      return /\.(ts|js|svelte)$/.test(name) && !name.endsWith('.test.ts') ? [path] : [];
    });
  }

  it('only src/lib/ipc/dialog.ts imports @tauri-apps/plugin-dialog', () => {
    const offenders = files(join(root, 'src'))
      .map((p) => relative(root, p).replaceAll('\\', '/'))
      .filter((p) => p !== helper && PLUGIN.test(readFileSync(join(root, p), 'utf8')));
    expect(offenders, 'open dialogs through src/lib/ipc/dialog.ts (it shows a pointer Windows hid while typing)').toEqual([]);
    expect(PLUGIN.test(readFileSync(join(root, helper), 'utf8'))).toBe(true);
  });

  it('control: the check catches both import forms', () => {
    expect(PLUGIN.test("import { open } from '@tauri-apps/plugin-dialog';")).toBe(true);
    expect(PLUGIN.test('const d = await import("@tauri-apps/plugin-dialog");')).toBe(true);
    expect(PLUGIN.test("import { open } from '../ipc/dialog';")).toBe(false);
  });
});
