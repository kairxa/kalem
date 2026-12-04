const BASE: Record<string, string> = {
  あ: 'a', い: 'i', う: 'u', え: 'e', お: 'o',
  か: 'ka', き: 'ki', く: 'ku', け: 'ke', こ: 'ko',
  さ: 'sa', し: 'shi', す: 'su', せ: 'se', そ: 'so',
  た: 'ta', ち: 'chi', つ: 'tsu', て: 'te', と: 'to',
  な: 'na', に: 'ni', ぬ: 'nu', ね: 'ne', の: 'no',
  は: 'ha', ひ: 'hi', ふ: 'fu', へ: 'he', ほ: 'ho',
  ま: 'ma', み: 'mi', む: 'mu', め: 'me', も: 'mo',
  や: 'ya', ゆ: 'yu', よ: 'yo',
  ら: 'ra', り: 'ri', る: 'ru', れ: 're', ろ: 'ro',
  わ: 'wa', ゐ: 'i', ゑ: 'e', を: 'o', ん: 'n',
  が: 'ga', ぎ: 'gi', ぐ: 'gu', げ: 'ge', ご: 'go',
  ざ: 'za', じ: 'ji', ず: 'zu', ぜ: 'ze', ぞ: 'zo',
  だ: 'da', ぢ: 'ji', づ: 'zu', で: 'de', ど: 'do',
  ば: 'ba', び: 'bi', ぶ: 'bu', べ: 'be', ぼ: 'bo',
  ぱ: 'pa', ぴ: 'pi', ぷ: 'pu', ぺ: 'pe', ぽ: 'po',
  ゔ: 'vu', ぁ: 'a', ぃ: 'i', ぅ: 'u', ぇ: 'e', ぉ: 'o',
};
const SMALL_Y: Record<string, string> = { ゃ: 'a', ゅ: 'u', ょ: 'o' };
const VOWEL_KANA = new Set(['あ', 'い', 'う', 'え', 'お']);
const MACRON: Record<string, string> = { a: 'ā', u: 'ū', e: 'ē', o: 'ō' };

function toHiragana(s: string): string {
  return [...s].map((c) => {
    const u = c.codePointAt(0)!;
    return u >= 0x30a1 && u <= 0x30f6 ? String.fromCodePoint(u - 0x60) : c;
  }).join('');
}

interface Mora {
  kana: string;
  roma: string;
}

function morae(kana: string): Mora[] {
  const chars = [...toHiragana(kana)];
  const out: Mora[] = [];
  for (let i = 0; i < chars.length; i++) {
    const c = chars[i];
    const next = chars[i + 1];
    if (next && SMALL_Y[next] && BASE[c]) {
      const b = BASE[c];
      const stem = b === 'shi' ? 'sh' : b === 'chi' ? 'ch' : b === 'ji' ? 'j' : b.slice(0, -1) + 'y';
      out.push({ kana: c + next, roma: stem + SMALL_Y[next] });
      i++;
    } else if (c === 'っ' || c === 'ー') {
      out.push({ kana: c, roma: '' });
    } else if (BASE[c] !== undefined) {
      out.push({ kana: c, roma: BASE[c] });
    } else {
      throw new Error(`hepburn: unexpected ${c} in ${kana}`);
    }
  }
  return out;
}

export function hepburn(kana: string): string {
  const m = morae(kana);
  let out = '';
  for (let i = 0; i < m.length; i++) {
    const { kana: k, roma } = m[i];
    const next = m[i + 1];
    if (k === 'っ') {
      if (next) out += next.roma.startsWith('ch') ? 't' : next.roma[0];
      continue;
    }
    if (k === 'ー') {
      const last = out.at(-1);
      if (last && MACRON[last]) out = out.slice(0, -1) + MACRON[last];
      continue;
    }
    if (k === 'ん') {
      out += next && (VOWEL_KANA.has(next.kana[0]) || next.roma.startsWith('y')) ? "n'" : 'n';
      continue;
    }
    out += roma;
    const v = roma.at(-1)!;
    const after = m[i + 2];
    const long =
      next &&
      ((v === 'o' && (next.kana === 'う' || next.kana === 'お')) ||
        (v === 'u' && next.kana === 'う') ||
        (v === 'a' && next.kana === 'あ') ||
        (v === 'e' && next.kana === 'え')) &&
      !(next.kana === 'う' && after?.kana === 'え');
    if (long) {
      out = out.slice(0, -1) + MACRON[v];
      i++;
    }
  }
  return out.charAt(0).toUpperCase() + out.slice(1);
}

const INITIAL = ['g', 'kk', 'n', 'd', 'tt', 'r', 'm', 'b', 'pp', 's', 'ss', '', 'j', 'jj', 'ch', 'k', 't', 'p', 'h'];
const MEDIAL = ['a', 'ae', 'ya', 'yae', 'eo', 'e', 'yeo', 'ye', 'o', 'wa', 'wae', 'oe', 'yo', 'u', 'wo', 'we', 'wi', 'yu', 'eu', 'ui', 'i'];
const FINAL = ['', 'k', 'k', 'k', 'n', 'n', 'n', 't', 'l', 'k', 'm', 'l', 'l', 'l', 'p', 'l', 'm', 'p', 'p', 't', 't', 'ng', 't', 't', 'k', 't', 'p', 't'];

export function revised(hangul: string): string {
  let out = '';
  for (const c of hangul) {
    const u = c.codePointAt(0)! - 0xac00;
    if (u < 0 || u > 11171) throw new Error(`revised: not a Hangul syllable: ${c} in ${hangul}`);
    out += INITIAL[Math.floor(u / 588)] + MEDIAL[Math.floor((u % 588) / 28)] + FINAL[u % 28];
  }
  return out.charAt(0).toUpperCase() + out.slice(1);
}

export function stripTones(s: string): string {
  return s
    .normalize('NFD')
    .replace(/ü/g, 'ü')
    .replace(/Ü/g, 'Ü')
    .replace(/[̀-ͯ]/g, '')
    .normalize('NFC');
}

export function selfCheck(): void {
  const cases: [string, string][] = [
    ['さとう', 'Satō'], ['いとう', 'Itō'], ['かとう', 'Katō'], ['おおの', 'Ōno'], ['こうの', 'Kōno'],
    ['いのうえ', 'Inoue'], ['ゆうこ', 'Yūko'], ['しょうた', 'Shōta'], ['ゆういち', 'Yūichi'],
    ['じゅんいち', "Jun'ichi"], ['しんや', "Shin'ya"], ['けんた', 'Kenta'], ['いっせい', 'Issei'],
    ['まっちゃ', 'Matcha'], ['けい', 'Kei'], ['にいみ', 'Niimi'], ['おおおか', 'Ōoka'], ['リョウ', 'Ryō'],
  ];
  for (const [kana, want] of cases) {
    const got = hepburn(kana);
    if (got !== want) throw new Error(`hepburn(${kana}) = ${got}, want ${want}`);
  }
  for (const [h, want] of [['지훈', 'Jihun'], ['서연', 'Seoyeon'], ['민준', 'Minjun'], ['은지', 'Eunji']]) {
    if (revised(h) !== want) throw new Error(`revised(${h}) = ${revised(h)}, want ${want}`);
  }
  if (stripTones('Guóqiáng Lǚ') !== 'Guoqiang Lü') throw new Error(`stripTones: ${stripTones('Guóqiáng Lǚ')}`);
}
