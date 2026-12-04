import { SAMPLE_LANG } from './mock-sample-lang.data';

export const SAMPLE_LANGS = ['en', 'id'] as const;
export type SampleLang = (typeof SAMPLE_LANGS)[number];

const KEEP = new Set(['root', 'path', 'id', 'key', 'rootId', 'parentId', 'yamlRaw', 'yamlSig', 'b64', 'mime', 'ext', 'statsCsv']);

const EXTRA: Record<string, Record<SampleLang, string>> = {
  Flashback: { en: 'Flashback', id: 'Kilas balik' },
  "Kai's letters": { en: "Kai's letters", id: 'Surat-surat Kai' },
  'Main plot': { en: 'Main plot', id: 'Alur utama' },
  Mood: { en: 'Mood', id: 'Suasana' },
  'Needs revision': { en: 'Needs revision', id: 'Perlu direvisi' },
  'Revised on': { en: 'Revised on', id: 'Direvisi pada' },
  'Scenes with Kai': { en: 'Scenes with Kai', id: 'Adegan dengan Kai' },
  Tension: { en: 'Tension', id: 'Ketegangan' },
  'The harbour': { en: 'The harbour', id: 'Pelabuhan' },
  lanterns: { en: 'lanterns', id: 'lentera' },
  night: { en: 'night', id: 'malam' },
  omen: { en: 'omen', id: 'pertanda' },
  rain: { en: 'rain', id: 'hujan' },
  reunion: { en: 'reunion', id: 'reuni' },
  ayah: { en: 'father', id: 'ayah' },
  surat: { en: 'letters', id: 'surat' },
  toko: { en: 'shop', id: 'toko' },
  'Shiomi map': { en: 'Shiomi map', id: 'Peta Shiomi' },
  'Ferry timetable 1989': { en: 'Ferry timetable 1989', id: 'Jadwal kapal 1989' },
  Interview: { en: 'Interview', id: 'Wawancara' },
};

function researchPath(s: string, lang: SampleLang): string {
  const m = /^(research\/)([^/]+?)(\.[A-Za-z0-9]+)$/.exec(s);
  return m && TABLE[m[2]] ? m[1] + TABLE[m[2]][lang] + m[3] : s;
}
const TABLE: Record<string, Record<SampleLang, string>> = { ...SAMPLE_LANG, ...EXTRA };

export function translate(s: string, lang: SampleLang): string {
  if (s.startsWith('research/')) return researchPath(s, lang);
  const hit = TABLE[s];
  if (hit) return hit[lang];
  if (s.includes('\n\n')) {
    const parts = s.split('\n\n');
    if (parts.some((p) => TABLE[p])) return parts.map((p) => TABLE[p]?.[lang] ?? p).join('\n\n');
  }
  return s;
}

function walk(v: unknown, lang: SampleLang, seen: WeakSet<object>): unknown {
  if (typeof v === 'string') return translate(v, lang);
  if (!v || typeof v !== 'object' || seen.has(v)) return v;
  seen.add(v);
  if (v instanceof Map) {
    for (const [k, x] of v) v.set(k, walk(x, lang, seen));
  } else if (Array.isArray(v)) {
    for (let i = 0; i < v.length; i++) v[i] = walk(v[i], lang, seen);
  } else {
    const o = v as Record<string, unknown>;
    for (const k of Object.keys(o)) {
      if (KEEP.has(k)) continue;
      const k2 = k.startsWith('research/') ? researchPath(k, lang) : k;
      const x = walk(o[k], lang, seen);
      if (k2 !== k) delete o[k];
      o[k2] = x;
    }
  }
  return v;
}

export function localiseSample(projects: Iterable<object>, recents: { title: string }[], lang: SampleLang): void {
  const seen = new WeakSet<object>();
  for (const p of projects) {
    walk(p, lang, seen);
    const q = p as { yamlRaw?: string; yamlSig?: string };
    delete q.yamlRaw;
    delete q.yamlSig;
  }
  for (const r of recents) r.title = translate(r.title, lang);
}
