import type { IpcError } from '../lib/ipc/types/IpcError';
import { themeFileName as fileName } from '../lib/themes/fileName';
import type { ThemeFile } from '../lib/ipc/types/ThemeFile';
import type { ThemeFileError } from '../lib/ipc/types/ThemeFileError';
import type { ThemesListing } from '../lib/ipc/types/ThemesListing';
import type { VibrancyApplied } from '../lib/ipc/types/VibrancyApplied';
import type { VibrancyResult } from '../lib/ipc/types/VibrancyResult';

export const MOCK_THEMES_DIR = '/mock/config/themes';
export const MAX_BYTES = 65_536;
export const MAX_FILES = 100;

export type VibrancyMode = 'mica' | 'acrylic' | 'vibrancy' | 'none' | 'fail' | 'transparency_off';

export interface MockThemeEntry {
  text?: string;
  bytes?: number;
  error?: ThemeFileError;
  link?: boolean;
  dir?: boolean;
}

export interface MockHostFile {
  text: string;
  bytes?: number;
  notUtf8?: boolean;
  dir?: boolean;
}

export interface MockThemeFileInit extends MockThemeEntry {
  file: string;
}

export interface MockThemesDump {
  files: [string, MockThemeEntry][];
  removed: [string, MockThemeEntry][];
  host: [string, MockHostFile][];
  vibrancy: VibrancyMode;
}

export type RefusalMessages = Record<string, string>;

const err = (kind: IpcError['kind'], message: string): IpcError => ({ kind, message });

const utf8Len = (s: string) => new TextEncoder().encode(s).length;
const isJson = (name: string) => name.toLowerCase().endsWith('.json');

export { fileName };

const baseName = (p: string) => p.split(/[\\/]/).pop() ?? '';
const isAbsolute = (p: string) => p.startsWith('/') || /^[A-Za-z]:\\/.test(p);

export class MockThemes {
  files = new Map<string, MockThemeEntry>();
  removed = new Map<string, MockThemeEntry>();
  host = new Map<string, MockHostFile>();
  vibrancy: VibrancyMode = 'none';

  constructor(private messages: RefusalMessages = {}) {}

  private refuse(code: string, kind: IpcError['kind'] = 'invalid'): IpcError {
    return err(kind, this.messages[code] ?? code);
  }

  reset(init: MockThemeFileInit[] = [], vibrancy: VibrancyMode = 'none'): void {
    this.setFiles(init);
    this.removed.clear();
    this.host.clear();
    this.vibrancy = vibrancy;
  }

  setFiles(list: MockThemeFileInit[]): void {
    this.files.clear();
    for (const { file, ...rest } of list) this.files.set(file, rest);
  }

  hostFile(path: string, text: string, opts: { bytes?: number; notUtf8?: boolean; dir?: boolean } = {}): void {
    this.host.set(path, { text, ...opts });
  }

  dump(): MockThemesDump {
    return structuredClone({ files: [...this.files], removed: [...this.removed], host: [...this.host], vibrancy: this.vibrancy });
  }

  restore(d: MockThemesDump): void {
    this.files = new Map(d.files);
    this.removed = new Map(d.removed ?? []);
    this.host = new Map(d.host);
    this.vibrancy = d.vibrancy;
  }

  private entryFile(name: string, e: MockThemeEntry): ThemeFile {
    const bytes = e.bytes ?? (e.text !== undefined ? utf8Len(e.text) : 0);
    if (e.error) return { file: name, bytes, text: null, error: e.error };
    if (bytes > MAX_BYTES) return { file: name, bytes, text: null, error: 'too_large' };
    const text = (e.text ?? '').replace(/^﻿/, '');
    return { file: name, bytes, text, error: null };
  }

  list(): ThemesListing {
    const names = [...this.files.entries()]
      .filter(([name, e]) => isJson(name) && !name.startsWith('.') && !e.link && !e.dir)
      .sort(([a], [b]) => {
        const x = a.toLowerCase();
        const y = b.toLowerCase();
        return x < y ? -1 : x > y ? 1 : a < b ? -1 : a > b ? 1 : 0;
      })
      .slice(0, MAX_FILES);
    return { dir: MOCK_THEMES_DIR, files: names.map(([name, e]) => this.entryFile(name, e)) };
  }

  import(path: string, replace = false): ThemeFile {
    if (!isAbsolute(path)) throw this.refuse('not_absolute');
    const src = this.host.get(path);
    if (!src) throw this.refuse('not_found', 'not_found');
    if (src.dir) throw this.refuse('not_file');
    const base = baseName(path);
    if (!isJson(base)) throw this.refuse('not_json_ext');
    const bytes = src.bytes ?? utf8Len(src.text);
    if (bytes > MAX_BYTES) throw this.refuse('too_large');
    if (src.notUtf8) throw this.refuse('not_utf8');
    const name = fileName(base);
    const there = this.files.get(name);
    const same = !!there && !there.dir && !there.link && !there.error && there.text === src.text && (there.bytes ?? utf8Len(there.text ?? '')) === bytes;
    if (there && !same && !replace) throw err('already_exists', `already exists: ${MOCK_THEMES_DIR}/${name}`);
    if (there && !same && !there.dir && !there.link) this.removed.set(name, there);
    if (!same) this.files.set(name, { text: src.text, ...(src.bytes !== undefined ? { bytes: src.bytes } : {}) });
    return this.entryFile(name, this.files.get(name)!);
  }

  remove(file: string): ThemesListing {
    if (/[\\/:\0]/.test(file) || file.startsWith('.') || !isJson(file)) throw this.refuse('bad_file');
    const e = this.files.get(file);
    if (e?.link || e?.dir) throw this.refuse('bad_file');
    if (!e) throw this.refuse('not_found', 'not_found');
    this.files.delete(file);
    this.removed.set(file, e);
    return this.list();
  }

  setVibrancy(effect: string, _dark: boolean): VibrancyResult {
    if (effect === 'none') return { applied: 'none', reason: null };
    const none = (reason: string): VibrancyResult => ({ applied: 'none', reason });
    switch (this.vibrancy) {
      case 'mica':
        return { applied: (effect === 'acrylic' ? 'acrylic' : 'mica') as VibrancyApplied, reason: null };
      case 'acrylic':
        return { applied: 'acrylic', reason: null };
      case 'vibrancy':
        return { applied: 'vibrancy', reason: null };
      case 'none':
        return none('unsupported');
      case 'fail':
        return none('failed: mock');
      case 'transparency_off':
        return none('transparency_off');
    }
  }
}
