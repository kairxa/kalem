import type { PackFailure } from '../lib/ipc/types/PackFailure';
import type { PackId } from '../lib/ipc/types/PackId';
import type { PackInfo } from '../lib/ipc/types/PackInfo';
import type { PackState } from '../lib/ipc/types/PackState';
import type { PacksStatus } from '../lib/ipc/types/PacksStatus';
import type { ThesaurusResult } from '../lib/ipc/types/ThesaurusResult';
import type { ThesaurusSense } from '../lib/ipc/types/ThesaurusSense';

export interface MockPacksConfig {
  installed?: PackId[];
  customWords?: string[];
  ignoredRules?: string[];
  failDownload?: Partial<Record<PackId, PackFailure>>;
}

export interface MockPacksDump {
  packs: PackInfo[];
  customWords: string[];
  ignoredRules: string[];
  failDownload: Partial<Record<PackId, PackFailure>>;
}

const SAMPLE_THESAURUS: Record<string, { lemma?: string; senses: ThesaurusSense[] }> = {
  quiet: {
    senses: [
      {
        pos: 'a',
        gloss: 'characterized by an absence of noise or agitation',
        synonyms: ['hushed', 'still', 'muted', 'subdued', 'tranquil', 'placid'],
        antonyms: ['loud', 'noisy'],
        related: ['serene', 'peaceful', 'calm'],
      },
      {
        pos: 'n',
        gloss: 'a period of calm weather or silence',
        synonyms: ['silence', 'stillness', 'hush', 'calm'],
        antonyms: ['noise'],
        related: [],
      },
    ],
  },
  quietly: {
    lemma: 'quiet',
    senses: [
      {
        pos: 'a',
        gloss: 'characterized by an absence of noise or agitation',
        synonyms: ['hushed', 'still', 'muted', 'subdued', 'tranquil'],
        antonyms: ['loud'],
        related: ['serene'],
      },
    ],
  },
  cold: {
    senses: [
      {
        pos: 'a',
        gloss: 'having a low or inadequate temperature',
        synonyms: ['chilly', 'frigid', 'icy', 'frosty', 'crisp', 'bleak'],
        antonyms: ['warm', 'hot'],
        related: ['glacial', 'wintry', 'biting'],
      },
      {
        pos: 'a',
        gloss: 'without warmth or affection',
        synonyms: ['aloof', 'distant', 'detached', 'frosty'],
        antonyms: ['warm'],
        related: ['icy', 'unfeeling'],
      },
    ],
  },
  walk: {
    senses: [
      {
        pos: 'v',
        gloss: 'use one’s feet to advance; advance by steps',
        synonyms: ['stroll', 'stride', 'pace', 'amble', 'wander', 'saunter'],
        antonyms: ['run'],
        related: ['tread', 'trudge'],
      },
      {
        pos: 'n',
        gloss: 'the act of traveling by foot',
        synonyms: ['stroll', 'ramble', 'promenade'],
        antonyms: [],
        related: [],
      },
    ],
  },
  walking: {
    lemma: 'walk',
    senses: [
      {
        pos: 'v',
        gloss: 'use one’s feet to advance; advance by steps',
        synonyms: ['stroll', 'stride', 'pace', 'amble', 'wander'],
        antonyms: ['run'],
        related: [],
      },
    ],
  },
  ferry: {
    senses: [
      {
        pos: 'n',
        gloss: 'a boat that transports people or vehicles across a body of water',
        synonyms: ['ferryboat', 'shuttle', 'vessel', 'barge'],
        antonyms: [],
        related: [],
      },
      {
        pos: 'v',
        gloss: 'transport from one place to another',
        synonyms: ['convey', 'carry', 'shuttle'],
        antonyms: [],
        related: [],
      },
    ],
  },
  lantern: {
    senses: [
      {
        pos: 'n',
        gloss: 'a light usually enclosed in a protective case with a handle',
        synonyms: ['lamp', 'beacon', 'torch', 'light'],
        antonyms: [],
        related: [],
      },
    ],
  },
  dark: {
    senses: [
      {
        pos: 'a',
        gloss: 'devoid of or deficient in light or brightness',
        synonyms: ['dim', 'shadowy', 'murky', 'gloomy', 'obscure', 'somber'],
        antonyms: ['bright', 'light'],
        related: ['dusky', 'unlit', 'pitch-black'],
      },
    ],
  },
  petrichor: {
    senses: [
      {
        pos: 'n',
        gloss: 'the earthy scent produced when rain falls on dry soil',
        synonyms: [],
        antonyms: [],
        related: [],
      },
    ],
  },
  run: {
    senses: [
      { pos: 'v', gloss: 'move fast by using one’s feet', synonyms: ['sprint', 'dash', 'race', 'bolt'], antonyms: ['walk'], related: ['hurry'] },
      { pos: 'v', gloss: 'direct or control an enterprise', synonyms: ['manage', 'operate', 'lead'], antonyms: [], related: [] },
      { pos: 'v', gloss: 'move along, of liquids', synonyms: ['flow', 'stream', 'trickle', 'pour'], antonyms: [], related: [] },
      { pos: 'v', gloss: 'stretch out over a distance or time', synonyms: ['extend', 'span', 'stretch'], antonyms: [], related: [] },
      { pos: 'n', gloss: 'a score in baseball made by a runner touching all bases', synonyms: ['tally'], antonyms: [], related: [] },
      { pos: 'n', gloss: 'the act of testing something', synonyms: ['trial', 'test'], antonyms: [], related: [] },
    ],
  },
};

const PACK_META: Record<PackId, { version: string; bytes: number }> = {
  'en-thesaurus': { version: '2025.1', bytes: 4_080_000 },
  'en-grammar': { version: '3.2.0', bytes: 3_250_000 },
};

const MOCK_WASM_BASE64 = 'AGFzbQEAAA==';

export class MockPacks {
  #packs = new Map<PackId, PackInfo>();
  #customWords: string[] = [];
  #ignoredRules: string[] = [];
  #failDownload: Partial<Record<PackId, PackFailure>> = {};
  #emit: (status: PacksStatus) => void;

  constructor(emit: (status: PacksStatus) => void, cfg?: MockPacksConfig) {
    this.#emit = emit;
    this.reset(cfg);
  }

  reset(cfg?: MockPacksConfig): void {
    this.#packs.clear();
    const installed = new Set<PackId>(cfg?.installed ?? []);
    for (const id of ['en-thesaurus', 'en-grammar'] as const) {
      const meta = PACK_META[id];
      const on = installed.has(id);
      this.#packs.set(id, {
        id,
        state: on ? 'installed' : 'not_installed',
        version: on ? meta.version : null,
        available_version: meta.version,
        installed_bytes: on ? meta.bytes : null,
        download_bytes: meta.bytes,
        progress: null,
        failure: null,
      });
    }
    this.#customWords = [...(cfg?.customWords ?? [])];
    this.#ignoredRules = [...(cfg?.ignoredRules ?? [])];
    this.#failDownload = { ...(cfg?.failDownload ?? {}) };
  }

  dump(): MockPacksDump {
    return {
      packs: (['en-thesaurus', 'en-grammar'] as const).map((id) => ({ ...this.#packs.get(id)! })),
      customWords: [...this.#customWords],
      ignoredRules: [...this.#ignoredRules],
      failDownload: { ...this.#failDownload },
    };
  }

  restore(d: MockPacksDump): void {
    this.#packs.clear();
    for (const p of d.packs) this.#packs.set(p.id, { ...p });
    this.#customWords = [...d.customWords];
    this.#ignoredRules = [...d.ignoredRules];
    this.#failDownload = { ...d.failDownload };
  }

  status(): PacksStatus {
    return {
      packs: (['en-thesaurus', 'en-grammar'] as const).map((id) => ({ ...this.#packs.get(id)! })),
      custom_words: [...this.#customWords],
      ignored_rules: [...this.#ignoredRules],
    };
  }

  setFailDownload(id: PackId, failure: PackFailure | null): void {
    if (failure) this.#failDownload[id] = failure;
    else delete this.#failDownload[id];
  }

  setProgress(id: PackId, downloaded: number, total: number | null): PacksStatus {
    const info = this.#packs.get(id);
    if (info) {
      info.state = 'downloading';
      info.progress = { downloaded, total };
      info.failure = null;
      this.#emit(this.status());
    }
    return this.status();
  }

  download(id: PackId): PacksStatus {
    const info = this.#packs.get(id);
    if (!info) return this.status();
    const fail = this.#failDownload[id];
    const meta = PACK_META[id];
    if (fail) {
      info.state = 'failed';
      info.progress = null;
      info.failure = fail;
      const out = this.status();
      this.#emit(out);
      return out;
    }
    info.state = 'installed';
    info.version = meta.version;
    info.installed_bytes = meta.bytes;
    info.progress = null;
    info.failure = null;
    const out = this.status();
    this.#emit(out);
    return out;
  }

  cancel(id: PackId): PacksStatus {
    const info = this.#packs.get(id);
    if (info && info.state === 'downloading') {
      info.state = info.version ? 'installed' : 'not_installed';
      info.progress = null;
      info.failure = null;
      this.#emit(this.status());
    }
    return this.status();
  }

  importLocal(id: PackId, path: string): PacksStatus {
    if (!path || path.includes('bad-sig')) {
      throw { kind: 'invalid', message: 'pack signature could not be verified' };
    }
    return this.download(id);
  }

  remove(id: PackId): PacksStatus {
    const info = this.#packs.get(id);
    if (info) {
      info.state = 'not_installed';
      info.version = null;
      info.installed_bytes = null;
      info.progress = null;
      info.failure = null;
      this.#emit(this.status());
    }
    return this.status();
  }

  readWasmBase64(id: PackId): string {
    const info = this.#packs.get(id);
    if (id !== 'en-grammar' || info?.state !== 'installed') {
      throw { kind: 'not_found', message: 'grammar pack is not installed' };
    }
    return MOCK_WASM_BASE64;
  }

  addCustomWord(word: string): PacksStatus {
    const cleaned = word.trim();
    if (!cleaned) throw { kind: 'invalid', message: 'invalid dictionary word' };
    const lower = cleaned.toLowerCase();
    if (!this.#customWords.some((w) => w.toLowerCase() === lower)) {
      this.#customWords.push(cleaned);
      this.#customWords.sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
      this.#emit(this.status());
    }
    return this.status();
  }

  removeCustomWord(word: string): PacksStatus {
    const lower = word.trim().toLowerCase();
    const next = this.#customWords.filter((w) => w.toLowerCase() !== lower);
    if (next.length !== this.#customWords.length) {
      this.#customWords = next;
      this.#emit(this.status());
    }
    return this.status();
  }

  ignoreRule(rule: string): PacksStatus {
    const cleaned = rule.trim();
    if (!cleaned) throw { kind: 'invalid', message: 'invalid rule name' };
    if (!this.#ignoredRules.includes(cleaned)) {
      this.#ignoredRules.push(cleaned);
      this.#ignoredRules.sort();
      this.#emit(this.status());
    }
    return this.status();
  }

  restoreRule(rule: string): PacksStatus {
    const cleaned = rule.trim();
    const next = this.#ignoredRules.filter((r) => r !== cleaned);
    if (next.length !== this.#ignoredRules.length) {
      this.#ignoredRules = next;
      this.#emit(this.status());
    }
    return this.status();
  }

  setState(id: PackId, state: PackState): PacksStatus {
    const info = this.#packs.get(id);
    if (info) {
      info.state = state;
      if (state === 'installed') {
        info.version = PACK_META[id].version;
        info.installed_bytes = PACK_META[id].bytes;
        info.failure = null;
        info.progress = null;
      } else if (state === 'not_installed') {
        info.version = null;
        info.installed_bytes = null;
        info.failure = null;
        info.progress = null;
      }
      this.#emit(this.status());
    }
    return this.status();
  }

  lookupThesaurus(word: string): ThesaurusResult {
    const trimmed = word.trim();
    const installed = this.#packs.get('en-thesaurus')?.state === 'installed';
    if (!installed || !trimmed) {
      return { query: trimmed, lemma: null, installed, senses: [] };
    }
    const lower = trimmed.toLowerCase();
    const hit = SAMPLE_THESAURUS[lower];
    if (!hit) {
      return { query: trimmed, lemma: null, installed: true, senses: [] };
    }
    return {
      query: trimmed,
      lemma: hit.lemma ?? lower,
      installed: true,
      senses: hit.senses.map((s) => ({
        pos: s.pos,
        gloss: s.gloss,
        synonyms: [...s.synonyms],
        antonyms: [...s.antonyms],
        related: [...s.related],
      })),
    };
  }
}
