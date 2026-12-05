import type { PackFailure } from '../lib/ipc/types/PackFailure';
import type { PackId } from '../lib/ipc/types/PackId';
import type { PackInfo } from '../lib/ipc/types/PackInfo';
import type { PackState } from '../lib/ipc/types/PackState';
import type { PacksStatus } from '../lib/ipc/types/PacksStatus';
import type { ThesaurusResult } from '../lib/ipc/types/ThesaurusResult';
import type { ThesaurusSense } from '../lib/ipc/types/ThesaurusSense';
import type { IdGrammarRules } from '../lib/writing/idGrammar';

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

interface MockSenseInput {
  pos: string;
  gloss: string;
  synonyms: string[];
  antonyms: string[];
  related: string[];
  register?: string | null;
  nuance?: string | null;
}

const SAMPLE_EN_THESAURUS: Record<string, { lemma?: string; senses: MockSenseInput[] }> = {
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

const SAMPLE_ID_THESAURUS: Record<string, { lemma?: string; senses: MockSenseInput[] }> = {
  menatap: {
    senses: [
      {
        pos: 'v',
        register: 'baku',
        gloss: 'melihat dengan penuh perhatian ke satu arah',
        nuance: 'lekat, sadar, sering membawa muatan emosi atau tekad',
        synonyms: ['memandang', 'mengamati', 'memerhatikan', 'menyaksikan', 'menilik'],
        antonyms: ['memalingkan', 'melengos'],
        related: [],
      },
      {
        pos: 'v',
        register: 'sastra',
        gloss: 'menatap dalam-dalam hingga seakan menembus batin',
        nuance: 'puitis dan intens; cocok untuk momen hening atau pengakuan',
        synonyms: ['menghunjamkan pandang', 'menatap tajam', 'memandang lekat', 'menekuri'],
        antonyms: ['berpaling'],
        related: [],
      },
    ],
  },
  menatapnya: {
    lemma: 'menatap',
    senses: [
      {
        pos: 'v',
        register: 'baku',
        gloss: 'melihat dengan penuh perhatian ke satu arah',
        nuance: 'lekat, sadar, sering membawa muatan emosi atau tekad',
        synonyms: ['memandang', 'mengamati', 'memerhatikan', 'menilik'],
        antonyms: ['melengos'],
        related: [],
      },
    ],
  },
  melirik: {
    senses: [
      {
        pos: 'v',
        register: 'baku',
        gloss: 'melihat sekilas dari sudut mata tanpa menoleh penuh',
        nuance: 'cepat, diam-diam, kadang ragu atau waspada',
        synonyms: ['mengerling', 'mengintip', 'mengintai', 'menjeling'],
        antonyms: ['menatap'],
        related: [],
      },
    ],
  },
  sunyi: {
    senses: [
      {
        pos: 'a',
        register: 'baku',
        gloss: 'tidak ada bunyi atau keramaian sama sekali',
        nuance: 'bedakan sunyi (emosional), hening (khusyuk/tenang), lengang (sepi ruang)',
        synonyms: ['hening', 'senyap', 'sepi', 'lengang', 'teduh'],
        antonyms: ['ramai', 'bising', 'gaduh'],
        related: [],
      },
      {
        pos: 'a',
        register: 'sastra',
        gloss: 'sunyi yang dalam, tenang, atau sedikit mencekam',
        nuance: 'lebih bertekstur daripada sekadar sepi',
        synonyms: ['hening', 'senyap', 'sunyi senyap', 'syahdu', 'khidmat'],
        antonyms: ['riuh', 'hingar-bingar'],
        related: [],
      },
    ],
  },
  hujan: {
    senses: [
      {
        pos: 'n',
        register: 'baku',
        gloss: 'air yang turun dari langit dalam berbagai intensitas',
        nuance: 'pilih intensitas yang pas untuk ritme adegan',
        synonyms: ['gerimis', 'rintik', 'hujan deras', 'hujan lebat', 'badai'],
        antonyms: ['kemarau', 'cerah'],
        related: [],
      },
    ],
  },
  berbisik: {
    senses: [
      {
        pos: 'v',
        register: 'baku',
        gloss: 'berbicara dengan suara sangat pelan hampir tak terdengar',
        nuance: 'rahasia, intim, takut terdengar, atau penuh kasih',
        synonyms: ['membisikkan', 'bergumam', 'menggumam', 'berdesis'],
        antonyms: ['berteriak', 'membentak'],
        related: [],
      },
    ],
  },
  kabur: {
    senses: [
      {
        pos: 'v',
        register: 'percakapan',
        gloss: 'pergi cepat-cepat melarikan diri dari tempat atau masalah',
        nuance: 'lugas dan kasual untuk dialog atau sudut pandang pertama',
        synonyms: ['minggat', 'ngacir', 'lari', 'melarikan diri'],
        antonyms: ['bertahan', 'menetap'],
        related: [],
      },
    ],
  },
};

const ALL_PACKS: readonly PackId[] = ['en-thesaurus', 'en-grammar', 'id-thesaurus', 'id-grammar'];

const PACK_META: Record<PackId, { version: string; bytes: number }> = {
  'en-thesaurus': { version: '2025.1', bytes: 4_080_000 },
  'en-grammar': { version: '3.2.0', bytes: 3_250_000 },
  'id-thesaurus': { version: '2026.1', bytes: 760_000 },
  'id-grammar': { version: '1.0.0', bytes: 17_500 },
};

const MOCK_WASM_BASE64 = 'AGFzbQEAAA==';

const MOCK_ID_GRAMMAR_RULES: IdGrammarRules = {
  v: 1,
  kata_baku: {
    praktek: 'praktik',
    resiko: 'risiko',
    sekedar: 'sekadar',
    merubah: 'mengubah',
    nafas: 'napas',
    aktifitas: 'aktivitas',
    analisa: 'analisis',
    apotik: 'apotek',
    atlit: 'atlet',
    silahkan: 'silakan',
    tentram: 'tenteram',
    terlanjur: 'telanjur',
    terpercaya: 'tepercaya',
    ijin: 'izin',
    nasehat: 'nasihat',
    lembab: 'lembap',
  },
  kata_baku_phrases: {
    'olah raga': 'olahraga',
    'suka cita': 'sukacita',
  },
  di_locations: ['rumah', 'sini', 'sana', 'situ', 'mana', 'atas', 'bawah', 'kamar', 'meja', 'jalan', 'kota', 'hutan'],
  di_valid_words: ['dia', 'diam', 'diri', 'dinas', 'dingin', 'dinding', 'diskusi', 'dibalik'],
  di_verbs: ['makan', 'baca', 'tulis', 'lihat', 'ambil', 'buat', 'berikan', 'katakan', 'lakukan', 'buka', 'tutup'],
  pleonasms: [
    ['agar supaya', 'agar'],
    ['demi untuk', 'demi'],
    ['adalah merupakan', 'merupakan'],
    ['naik ke atas', 'naik'],
    ['saling bantu-membantu', 'saling membantu'],
  ],
  plural_quantifiers: ['para', 'banyak', 'semua', 'beberapa', 'sejumlah', 'berbagai'],
  lexical_reduplications: ['kupu-kupu', 'undang-undang', 'laki-laki', 'mata-mata', 'pelan-pelan', 'tiba-tiba'],
  dialogue_tags: ['katanya', 'ujarnya', 'tanyanya', 'jawabnya', 'bisiknya', 'gumamnya', 'sahutnya'],
  crutch_words: ['tiba-tiba', 'sebenarnya', 'sebetulnya', 'entah mengapa', 'pada dasarnya'],
  stopwords: ['yang', 'dan', 'di', 'ke', 'dari', 'ini', 'itu', 'tidak', 'dengan', 'untuk', 'pada', 'adalah', 'akan', 'sudah', 'dia', 'aku', 'saya', 'mereka'],
};

function toSense(s: MockSenseInput): ThesaurusSense {
  return {
    pos: s.pos,
    gloss: s.gloss,
    synonyms: [...s.synonyms],
    antonyms: [...s.antonyms],
    related: [...s.related],
    register: s.register ?? null,
    nuance: s.nuance ?? null,
  };
}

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
    for (const id of ALL_PACKS) {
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
      packs: ALL_PACKS.map((id) => ({ ...this.#packs.get(id)! })),
      customWords: [...this.#customWords],
      ignoredRules: [...this.#ignoredRules],
      failDownload: { ...this.#failDownload },
    };
  }

  restore(d: MockPacksDump): void {
    this.#packs.clear();
    for (const p of d.packs) this.#packs.set(p.id, { ...p });
    for (const id of ALL_PACKS) {
      if (!this.#packs.has(id)) {
        const meta = PACK_META[id];
        this.#packs.set(id, {
          id,
          state: 'not_installed',
          version: null,
          available_version: meta.version,
          installed_bytes: null,
          download_bytes: meta.bytes,
          progress: null,
          failure: null,
        });
      }
    }
    this.#customWords = [...d.customWords];
    this.#ignoredRules = [...d.ignoredRules];
    this.#failDownload = { ...d.failDownload };
  }

  status(): PacksStatus {
    return {
      packs: ALL_PACKS.map((id) => ({ ...this.#packs.get(id)! })),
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

  readGrammarJson(id: PackId): string {
    const info = this.#packs.get(id);
    if (id !== 'id-grammar' || info?.state !== 'installed') {
      throw { kind: 'not_found', message: 'Indonesian grammar pack is not installed' };
    }
    return JSON.stringify(MOCK_ID_GRAMMAR_RULES);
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

  lookupThesaurus(word: string, lang?: string | null): ThesaurusResult {
    const trimmed = word.trim();
    const normLang = lang === 'id' ? 'id' : lang === 'en' ? 'en' : null;
    const enOn = this.#packs.get('en-thesaurus')?.state === 'installed';
    const idOn = this.#packs.get('id-thesaurus')?.state === 'installed';
    if ((!enOn && !idOn) || !trimmed) {
      return { query: trimmed, lemma: null, installed: enOn || idOn, lang: normLang, senses: [] };
    }
    const lower = trimmed.toLowerCase();
    const order: readonly ('en' | 'id')[] = normLang === 'id' ? ['id', 'en'] : ['en', 'id'];
    let firstLang: 'en' | 'id' | null = null;
    for (const candidate of order) {
      if (candidate === 'en' && !enOn) continue;
      if (candidate === 'id' && !idOn) continue;
      if (!firstLang) firstLang = candidate;
      const table = candidate === 'id' ? SAMPLE_ID_THESAURUS : SAMPLE_EN_THESAURUS;
      const hit = table[lower];
      if (hit) {
        return {
          query: trimmed,
          lemma: hit.lemma ?? lower,
          installed: true,
          lang: candidate,
          senses: hit.senses.map(toSense),
        };
      }
    }
    return { query: trimmed, lemma: null, installed: true, lang: firstLang, senses: [] };
  }
}
