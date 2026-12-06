import { t } from '../i18n';
import { ipc, type GeneratedName, type NameFilter, type NamePart, type NamesInfo } from '../ipc';
import { settings, type NamesFilterSetting } from './settings.svelte';
import { ui } from './ui.svelte';

const LIST_SIZE = 20;
export const FILTER_MS = 250;

export interface NameRow {
  key: number;
  name: GeneratedName;
  locked: number[];
}

export const culturesOf = (name: Pick<GeneratedName, 'culture'>): string[] => name.culture.split('+');

export function familyCultures(info: NamesInfo | null, chosen: readonly string[]): string[] {
  const all = info?.cultures ?? [];
  const pool = chosen.length ? all.filter((c) => chosen.includes(c.code)) : all;
  return pool.filter((c) => c.families > 0 && c.given > 0 && c.family > 0).map((c) => c.code);
}

export function rerollFilter(row: NameRow, base: NamesFilterSetting): NameFilter {
  const parts = row.name.parts;
  const lockedPart = (kind: NamePart['kind']) => row.locked.map((i) => parts[i]).find((p) => p?.kind === kind) ?? null;
  const given = lockedPart('given');
  const family = lockedPart('family');
  const cultures = culturesOf(row.name);
  return {
    cultures,
    gender: base.gender,
    commonness: base.commonness,
    count: 1,
    mix: cultures.length > 1,
    seed: null,
    fixed: given || family ? { given, family } : null,
  };
}

class NamesStore {
  info = $state.raw<NamesInfo | null>(null);
  rows = $state.raw<NameRow[]>([]);
  shortlist = $state.raw<GeneratedName[]>([]);
  loading = $state(false);
  #key = 1;
  #shortQueue: Promise<unknown> = Promise.resolve();
  #shortPending = 0;
  #regen: ReturnType<typeof setTimeout> | null = null;
  #genToken = 0;
  #epoch = 0;
  #shortRead = false;

  get filter(): NamesFilterSetting {
    return settings.namesFilter;
  }

  nameFilter(count = LIST_SIZE): NameFilter {
    const f = this.filter;
    const mix = f.mix && familyCultures(this.info, f.cultures).length >= 2;
    return { cultures: [...f.cultures], gender: f.gender, commonness: f.commonness, count, mix, seed: null, fixed: null };
  }

  setFilter(patch: Partial<NamesFilterSetting>): void {
    settings.set('namesFilter', { ...this.filter, ...patch });
    if (this.#regen) clearTimeout(this.#regen);
    this.#regen = setTimeout(() => {
      this.#regen = null;
      void this.generate();
    }, FILTER_MS);
  }

  toggleCulture(code: string): void {
    const now = this.filter.cultures;
    this.setFilter({ cultures: now.includes(code) ? now.filter((c) => c !== code) : [...now, code].sort() });
  }

  async ensureInfo(): Promise<NamesInfo | null> {
    if (this.info) return this.info;
    try {
      this.info = await ipc.namesInfo();
    } catch (e) {
      ui.report(e);
    }
    return this.info;
  }

  async ensureShortlist(): Promise<void> {
    if (this.#shortRead) return;
    const epoch = this.#epoch;
    this.#shortRead = true;
    try {
      const list = await ipc.namesShortlist();
      if (epoch === this.#epoch) this.shortlist = list;
    } catch (e) {
      if (epoch === this.#epoch) this.#shortRead = false;
      console.warn('[kalem] names_shortlist', e);
    }
  }

  async open(): Promise<void> {
    const epoch = this.#epoch;
    const asked = this.#genToken;
    if (!this.info) {
      try {
        const info = await ipc.namesInfo();
        if (epoch !== this.#epoch) return;
        this.info = info;
      } catch (e) {
        if (epoch !== this.#epoch) return;
        ui.report(e);
      }
    }
    try {
      const list = await ipc.namesShortlist();
      if (epoch !== this.#epoch) return;
      this.shortlist = list;
      this.#shortRead = true;
    } catch (e) {
      if (epoch !== this.#epoch) return;
      console.warn('[kalem] names_shortlist', e);
    }
    if (!this.rows.length && this.#genToken === asked) await this.generate();
  }

  async generate(): Promise<void> {
    if (this.#regen) clearTimeout(this.#regen);
    this.#regen = null;
    const token = ++this.#genToken;
    this.loading = true;
    try {
      const list = await ipc.namesGenerate(this.nameFilter());
      if (token === this.#genToken) this.rows = list.map((name) => ({ key: this.#key++, name, locked: [] }));
    } catch (e) {
      if (token === this.#genToken) ui.report(e);
    } finally {
      if (token === this.#genToken) this.loading = false;
    }
  }

  toggleLock(key: number, part: number): void {
    this.rows = this.rows.map((r) => (r.key !== key ? r : { ...r, locked: r.locked.includes(part) ? r.locked.filter((p) => p !== part) : [...r.locked, part] }));
  }

  async reroll(key: number): Promise<void> {
    const row = this.rows.find((r) => r.key === key);
    if (!row) return;
    const epoch = this.#epoch;
    let next: GeneratedName[];
    try {
      next = await ipc.namesGenerate(rerollFilter(row, this.filter));
    } catch (e) {
      if (epoch === this.#epoch) ui.report(e);
      return;
    }
    if (epoch !== this.#epoch) return;
    const name = next[0];
    if (!name) return;
    const locked = row.locked.map((i) => row.name.parts[i]).flatMap((p) => {
      const j = name.parts.findIndex((q) => q.kind === p?.kind && q.text === p?.text);
      return j < 0 ? [] : [j];
    });
    this.rows = this.rows.map((r) => (r.key === key ? { key, name, locked } : r));
  }

  starred(display: string): boolean {
    return this.shortlist.some((n) => n.display === display);
  }

  toggleStar(name: GeneratedName): Promise<void> {
    return this.#star(name, !this.starred(name.display));
  }

  removeStar(display: string): Promise<void> {
    const name = this.shortlist.find((n) => n.display === display);
    return name ? this.#star(name, false) : Promise.resolve();
  }

  #star(name: GeneratedName, on: boolean): Promise<void> {
    const epoch = this.#epoch;
    const rest = this.shortlist.filter((n) => n.display !== name.display);
    this.shortlist = on ? [...rest, name] : rest;
    this.#shortPending++;
    const run = this.#shortQueue.then(async () => {
      if (epoch !== this.#epoch) return;
      let list: GeneratedName[] | null = null;
      try {
        list = await ipc.namesShortlistToggle(name, on);
      } catch (e) {
        if (epoch !== this.#epoch) return;
        ui.report(e);
        list = await ipc.namesShortlist().catch(() => null);
      }
      if (epoch !== this.#epoch) return;
      if (--this.#shortPending === 0 && list) this.shortlist = list;
    });
    this.#shortQueue = run;
    return run;
  }

  async copy(display: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(display);
      ui.toast(t('names.copied', { name: display }), 'info', { key: 'names-copy', ms: 2500 });
    } catch {
      ui.toast(t('names.copyFailed', { name: display }), 'warn', { key: 'names-copy' });
    }
  }

  reset(): void {
    if (this.#regen) clearTimeout(this.#regen);
    this.#regen = null;
    this.#epoch++;
    this.#genToken++;
    this.#shortQueue = Promise.resolve();
    this.#shortPending = 0;
    this.shortlist = [];
    this.rows = [];
    this.loading = false;
    this.#shortRead = false;
  }
}

export const names = new NamesStore();
