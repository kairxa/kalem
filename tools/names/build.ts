import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { isPinyin } from './pinyin.ts';
import { hepburn, revised, selfCheck, stripTones } from './romanize.ts';

const ROOT = join(import.meta.dir, '..', '..');
const CACHE = join(import.meta.dir, '.cache');
const OUT = join(ROOT, 'src-tauri', 'resources', 'names.v1.json');
const UA = 'kalem-names-build/1.0 (https://github.com/kairxa; kairxa@gmail.com)';

type Gender = 'm' | 'f' | 'u';
interface Name {
  t: string;
  n?: string;
  g?: Gender;
  w: number;
}
interface Culture {
  name: string;
  order: 'given-family' | 'family-given' | 'single';
  families: number;
  macrons: boolean;
  given?: Name[];
  family?: Name[];
  single?: Name[];
}

async function cached(file: string, fetcher: () => Promise<Uint8Array | string>): Promise<Buffer> {
  const path = join(CACHE, file);
  if (!existsSync(path)) {
    mkdirSync(dirname(path), { recursive: true });
    console.log(`fetching ${file}`);
    const data = await fetcher();
    writeFileSync(path, data);
  }
  return readFileSync(path);
}

async function download(url: string): Promise<Uint8Array> {
  const res = await fetch(url, { headers: { 'User-Agent': UA } });
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return new Uint8Array(await res.arrayBuffer());
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function sparql(file: string, query: string): Promise<Record<string, string>[]> {
  const buf = await cached(`wikidata/${file}.json`, async () => {
    for (let attempt = 1; ; attempt++) {
      const url = 'https://query.wikidata.org/sparql?format=json&query=' + encodeURIComponent(query);
      const res = await fetch(url, { headers: { 'User-Agent': UA, Accept: 'application/sparql-results+json' } });
      if (res.ok) {
        const json = (await res.json()) as { results: { bindings: Record<string, { value: string }>[] } };
        const rows = json.results.bindings.map((b) => Object.fromEntries(Object.entries(b).map(([k, v]) => [k, v.value])));
        await sleep(1500);
        return JSON.stringify(rows, null, 0);
      }
      if (attempt >= 3) throw new Error(`wikidata ${file}: HTTP ${res.status}`);
      await sleep(10_000 * attempt);
    }
  });
  return JSON.parse(buf.toString('utf8'));
}

const SEX_M = 'wd:Q6581097';
const SEX_F = 'wd:Q6581072';
const LATIN_NAME = /^\p{Lu}[\p{Ll}\p{Lm}'’-]*(?:[ -]\p{Lu}[\p{Ll}\p{Lm}'’-]*)?$/u;

function genderOf(m: number, f: number): Gender {
  if (m + f === 0) return 'u';
  if (m >= 0.8 * (m + f)) return 'm';
  if (f >= 0.8 * (m + f)) return 'f';
  return 'u';
}

function merge(list: Name[], limit: number): Name[] {
  const by = new Map<string, Name>();
  for (const n of list) {
    const old = by.get(n.t);
    if (old) {
      old.w += n.w;
      old.n ??= n.n;
      if (old.g && n.g && old.g !== n.g) old.g = 'u';
    } else by.set(n.t, { ...n });
  }
  return [...by.values()].sort((a, b) => b.w - a.w || (a.t < b.t ? -1 : 1)).slice(0, limit);
}

const values = (qids: string[]) => qids.map((q) => `wd:${q}`).join(' ');

function givenQuery(countries: string[], nativeLang: string | null, limit: number): string {
  const nat = nativeLang ? `OPTIONAL { ?name rdfs:label ?nat FILTER(LANG(?nat) = '${nativeLang}') }` : '';
  return `SELECT ?name ?en ${nativeLang ? '?nat' : ''} (COUNT(DISTINCT ?p) AS ?n)
  (SUM(IF(BOUND(?sex) && ?sex = ${SEX_M}, 1, 0)) AS ?m) (SUM(IF(BOUND(?sex) && ?sex = ${SEX_F}, 1, 0)) AS ?f)
WHERE { VALUES ?c { ${values(countries)} } ?p wdt:P27 ?c; wdt:P31 wd:Q5; wdt:P735 ?name .
  OPTIONAL { ?p wdt:P21 ?sex } OPTIONAL { ?name rdfs:label ?en FILTER(LANG(?en) = 'en') } ${nat} }
GROUP BY ?name ?en ${nativeLang ? '?nat' : ''} ORDER BY DESC(?n) LIMIT ${limit}`;
}

function familyQuery(countries: string[], nativeLang: string | null, limit: number): string {
  const nat = nativeLang ? `OPTIONAL { ?name rdfs:label ?nat FILTER(LANG(?nat) = '${nativeLang}') }` : '';
  return `SELECT ?name ?en ${nativeLang ? '?nat' : ''} (COUNT(DISTINCT ?p) AS ?n)
WHERE { VALUES ?c { ${values(countries)} } ?p wdt:P27 ?c; wdt:P31 wd:Q5; wdt:P734 ?name .
  OPTIONAL { ?name rdfs:label ?en FILTER(LANG(?en) = 'en') } ${nat} }
GROUP BY ?name ?en ${nativeLang ? '?nat' : ''} ORDER BY DESC(?n) LIMIT ${limit}`;
}

function singleQuery(provinces: string[], limit: number): string {
  return `SELECT ?label (COUNT(DISTINCT ?p) AS ?n)
  (SUM(IF(BOUND(?sex) && ?sex = ${SEX_M}, 1, 0)) AS ?m) (SUM(IF(BOUND(?sex) && ?sex = ${SEX_F}, 1, 0)) AS ?f)
WHERE { VALUES ?prov { ${values(provinces)} } ?p wdt:P27 wd:Q252 ; wdt:P19 ?place . ?place wdt:P131* ?prov .
  ?p rdfs:label ?label FILTER(LANG(?label) = 'id') FILTER(!CONTAINS(?label, ' '))
  OPTIONAL { ?p wdt:P21 ?sex } }
GROUP BY ?label ORDER BY DESC(?n) LIMIT ${limit}`;
}

function rows(
  list: Record<string, string>[],
  opts: { gendered: boolean; romanise?: (r: Record<string, string>) => string | null; native?: (s: string) => boolean },
): Name[] {
  const by = new Map<string, { n: number; m: number; f: number; nat?: string }>();
  for (const r of list) {
    const t = opts.romanise ? opts.romanise(r) : (r.en ?? r.label);
    if (!t || !LATIN_NAME.test(t)) continue;
    const old = by.get(t) ?? { n: 0, m: 0, f: 0 };
    old.n += Number(r.n) || 1;
    old.m += Number(r.m) || 0;
    old.f += Number(r.f) || 0;
    if (!old.nat && r.nat && (!opts.native || opts.native(r.nat))) old.nat = r.nat;
    by.set(t, old);
  }
  return [...by].map(([t, x]) => ({
    t,
    w: x.n,
    ...(x.nat ? { n: x.nat } : {}),
    ...(opts.gendered ? { g: genderOf(x.m, x.f) } : {}),
  }));
}

const isHan = (s: string) => /^[\p{Script=Han}]+$/u.test(s);
const isHangul = (s: string) => /^[가-힣]+$/u.test(s);
const isArabic = (s: string) => /^[\p{Script=Arabic} ]+$/u.test(s);

async function english(): Promise<Culture> {
  const given: Record<string, string>[] = [];
  for (const c of ['Q30', 'Q145', 'Q16', 'Q408', 'Q27', 'Q664']) {
    given.push(...(await sparql(`en-given-${c}`, givenQuery([c], null, 900))));
  }
  const zip = await cached('en/census-2010-surnames.zip', () => download('https://www2.census.gov/topics/genealogy/2010surnames/names.zip'));
  const proc = Bun.spawnSync(['unzip', '-p', join(CACHE, 'en/census-2010-surnames.zip'), 'Names_2010Census.csv']);
  if (proc.exitCode !== 0 || !zip.length) throw new Error('unzip failed: ' + proc.stderr.toString());
  const family: Name[] = [];
  given.forEach((r) => WESTERN.add((r.en ?? r.label ?? '').toLowerCase()));
  for (const line of proc.stdout.toString().split('\n').slice(1)) {
    const [raw, , count] = line.split(',');
    if (!raw || raw === 'ALL OTHER NAMES' || !/^[A-Z]+$/.test(raw)) continue;
    let t = raw.charAt(0) + raw.slice(1).toLowerCase();
    if (/^Mc[a-z]/.test(t)) t = 'Mc' + t.charAt(2).toUpperCase() + t.slice(3);
    family.push({ t, w: Number(count) });
    if (family.length <= 5000) WESTERN.add(t.toLowerCase());
  }
  return {
    name: 'English',
    order: 'given-family',
    families: 1,
    macrons: false,
    given: merge(rows(given, { gendered: true }), 400),
    family: merge(family, 400),
  };
}

async function spanish(): Promise<Culture> {
  const c = ['Q29', 'Q96', 'Q414', 'Q739'];
  const given = await sparql('es-given', givenQuery(c, null, 900));
  const family = await sparql('es-family', familyQuery(c, null, 600));
  [...given, ...family].forEach((r) => WESTERN.add((r.en ?? r.label ?? '').toLowerCase()));
  return {
    name: 'Spanish',
    order: 'given-family',
    families: 2,
    macrons: false,
    given: merge(rows(given, { gendered: true }), 400),
    family: merge(rows(family, { gendered: false }), 400),
  };
}

const ARAB = ['Q79', 'Q851', 'Q810', 'Q858', 'Q796', 'Q822', 'Q1028', 'Q262', 'Q948', 'Q219060', 'Q878', 'Q817', 'Q805', 'Q1049', 'Q1016', 'Q842', 'Q846', 'Q398'];
async function arabic(): Promise<Culture> {
  const given = await sparql('ar-given', givenQuery(ARAB, 'ar', 900));
  const family = await sparql('ar-family', familyQuery(ARAB, 'ar', 600));
  return {
    name: 'Arabic',
    order: 'given-family',
    families: 1,
    macrons: false,
    given: merge(rows(given, { gendered: true, native: isArabic }), 400),
    family: merge(rows(family, { gendered: false, native: isArabic }), 300),
  };
}

async function chinese(): Promise<Culture> {
  const c = ['Q148', 'Q865', 'Q8646'];
  const given = await sparql('zh-given', givenQuery(c, 'zh', 900));
  const family = await sparql('zh-family', familyQuery(c, 'zh', 600));
  const pinyin = (r: Record<string, string>) => {
    if (!r.en || !r.nat || !isHan(r.nat)) return null;
    const t = stripTones(r.en);
    return isPinyin(t) ? t : null;
  };
  return {
    name: 'Chinese',
    order: 'family-given',
    families: 1,
    macrons: false,
    given: merge(rows(given, { gendered: true, romanise: pinyin, native: isHan }), 400),
    family: merge(rows(family, { gendered: false, romanise: pinyin, native: isHan }), 300),
  };
}

async function korean(): Promise<Culture> {
  const c = ['Q884', 'Q423'];
  const given = await sparql('ko-given', givenQuery(c, 'ko', 900));
  const family = await sparql('ko-family', familyQuery(c, 'ko', 400));
  const rr = (r: Record<string, string>) => (r.nat && isHangul(r.nat) ? revised(r.nat) : null);
  const customary = (r: Record<string, string>) =>
    r.nat && isHangul(r.nat) && [...r.nat].length <= 2 ? (r.en ?? r.label ?? null) : null;
  return {
    name: 'Korean',
    order: 'family-given',
    families: 1,
    macrons: false,
    given: merge(rows(given, { gendered: true, romanise: rr, native: isHangul }), 400),
    family: merge(rows(family, { gendered: false, romanise: customary, native: isHangul }), 200),
  };
}

const WESTERN = new Set<string>();

async function indonesian(western: ReadonlySet<string>): Promise<Culture> {
  const given = await sparql('id-given', givenQuery(['Q252'], null, 900));
  const family = (await sparql('id-family', familyQuery(['Q252'], null, 400))).filter(
    (r) => !western.has((r.en ?? r.label ?? '').toLowerCase()),
  );
  return {
    name: 'Indonesian',
    order: 'given-family',
    families: 1,
    macrons: false,
    given: merge(rows(given, { gendered: true }), 400),
    family: merge(rows(family, { gendered: false }), 300),
  };
}

async function single(code: string, name: string, provinces: string[]): Promise<Culture> {
  const list = await sparql(`${code}-single`, singleQuery(provinces, 1200));
  return { name, order: 'single', families: 0, macrons: false, single: merge(rows(list, { gendered: true }), 500) };
}

const JPND = 'https://raw.githubusercontent.com/shuheilocale/japanese-personal-name-dataset/main/japanese_personal_name_dataset/dataset/';
async function japanese(): Promise<Culture> {
  const csv = async (f: string) => (await cached(`ja/${f}.csv`, () => download(JPND + f + '.csv'))).toString('utf8');
  const given: Name[] = [];
  for (const [file, g] of [['first_name_man_opti', 'm'], ['first_name_woman_opti', 'f']] as const) {
    for (const line of (await csv(file)).split('\n')) {
      const [kana, , ...kanji] = line.trim().split(',');
      if (!kana) continue;
      given.push({ t: hepburn(kana), n: kana, g, w: Math.max(1, kanji.filter(Boolean).length) });
    }
  }
  const family: Name[] = [];
  for (const line of (await csv('last_name_org')).split('\n')) {
    const [kanji, count, kana] = line.trim().split(',');
    if (!kanji || !kana) continue;
    family.push({ t: hepburn(kana), n: kanji, w: Number(count) || 1 });
  }
  return { name: 'Japanese', order: 'family-given', families: 1, macrons: true, given: merge(given, 943), family: merge(family, 700) };
}

selfCheck();
const en = await english();
const es = await spanish();
const cultures: Record<string, Culture> = {
  ar: await arabic(),
  en,
  es,
  id: await indonesian(WESTERN),
  ja: await japanese(),
  jv: await single('jv', 'Javanese', ['Q3557', 'Q3586', 'Q3741']),
  ko: await korean(),
  su: await single('su', 'Sundanese', ['Q3724', 'Q3540']),
  zh: await chinese(),
};
const sources = [
  {
    id: 'wikidata',
    title: 'Wikidata: given and family names of people by citizenship; single names of people born in Java',
    url: 'https://www.wikidata.org/',
    licence: 'CC0-1.0',
    cultures: ['ar', 'en', 'es', 'id', 'jv', 'ko', 'su', 'zh'],
  },
  {
    id: 'census2010',
    title: 'U.S. Census Bureau: Frequently Occurring Surnames from the 2010 Census',
    url: 'https://www.census.gov/topics/population/genealogy/data/2010_surnames.html',
    licence: 'public-domain',
    cultures: ['en'],
  },
  {
    id: 'jpnd',
    title: 'Japanese Personal Name Dataset, Copyright (c) 2022 shuheilocale',
    url: 'https://github.com/shuheilocale/japanese-personal-name-dataset',
    licence: 'MIT',
    cultures: ['ja'],
  },
];

const problems: string[] = [];
for (const [code, c] of Object.entries(cultures)) {
  const count = (l: Name[] | undefined, g?: Gender) => (l ?? []).filter((n) => !g || n.g === g).length;
  const line = `${code}: given ${count(c.given)} (m ${count(c.given, 'm')}, f ${count(c.given, 'f')}, u ${count(c.given, 'u')}), family ${count(c.family)}, single ${count(c.single)}`;
  console.log(line);
  if (c.order === 'single') {
    if (count(c.single) < 60) problems.push(`${code}: fewer than 60 single names`);
  } else {
    if (count(c.given) < 100 || count(c.given, 'm') < 30 || count(c.given, 'f') < 30) problems.push(`${code}: given list too small (${line})`);
    if (count(c.family) < 50) problems.push(`${code}: family list too small`);
  }
}
const odd = [...(cultures.ja.given ?? []), ...(cultures.ja.family ?? [])].filter((n) => /ou|uu|oo|aa/i.test(n.t));
console.log(`ja spellings with ou/uu/oo/aa (review them against the exception list in core/tests/names.rs): ${odd.map((n) => `${n.t} (${n.n})`).join(', ')}`);

const name = (n: Name) => JSON.stringify({ t: n.t, ...(n.n ? { n: n.n } : {}), ...(n.g ? { g: n.g } : {}), w: n.w });
let out = `{"v":1,"sources":${JSON.stringify(sources)},\n"cultures":{`;
out += Object.entries(cultures)
  .map(([code, c]) => {
    const head = JSON.stringify({ name: c.name, order: c.order, families: c.families, macrons: c.macrons }).slice(0, -1);
    const lists = (['given', 'family', 'single'] as const)
      .filter((k) => c[k]?.length)
      .map((k) => `,"${k}":[\n${c[k]!.map(name).join(',\n')}]`)
      .join('');
    return `\n${JSON.stringify(code)}:${head}${lists}}`;
  })
  .join(',');
out += '}}\n';
writeFileSync(OUT, out);
console.log(`wrote ${OUT}: ${(out.length / 1024).toFixed(0)} KB (${Buffer.byteLength(out)} bytes)`);
if (problems.length) {
  console.error('PROBLEMS:\n' + problems.join('\n'));
  process.exit(1);
}
