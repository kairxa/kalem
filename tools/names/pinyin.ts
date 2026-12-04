const INITIALS = ['zh', 'ch', 'sh', 'b', 'p', 'm', 'f', 'd', 't', 'n', 'l', 'g', 'k', 'h', 'j', 'q', 'x', 'r', 'z', 'c', 's', 'y', 'w', ''];
const FINALS = ['a', 'o', 'e', 'ai', 'ei', 'ao', 'ou', 'an', 'en', 'ang', 'eng', 'ong', 'er', 'i', 'ia', 'ie', 'iao', 'iu', 'ian', 'in', 'iang', 'ing', 'iong', 'u', 'ua', 'uo', 'uai', 'ui', 'uan', 'un', 'uang', 'ü', 'üe', 'üan', 'ün', 'ue', 'v', 've'];

function allowed(ini: string, fin: string): boolean {
  const palatal = ini === 'j' || ini === 'q' || ini === 'x';
  if (palatal) return fin.startsWith('i') || fin.startsWith('ü') || ['u', 'ue', 'uan', 'un'].includes(fin);
  if (fin.startsWith('ü') || fin === 'v' || fin === 've') return ini === 'n' || ini === 'l';
  if (ini === 'y') return ['a', 'o', 'e', 'ao', 'ou', 'an', 'ang', 'i', 'in', 'ing', 'ong', 'u', 'ue', 'uan', 'un'].includes(fin);
  if (ini === 'w') return ['a', 'o', 'ai', 'ei', 'an', 'en', 'ang', 'eng', 'u'].includes(fin);
  if (['zh', 'ch', 'sh', 'r', 'z', 'c', 's'].includes(ini) && /^i./.test(fin)) return false;
  if (['g', 'k', 'h', 'f'].includes(ini) && fin.startsWith('i')) return false;
  if (ini === '' && /^(i|u|ü|v)/.test(fin)) return false;
  return true;
}

const SYLLABLES: ReadonlySet<string> = new Set(
  INITIALS.flatMap((i) => FINALS.filter((f) => allowed(i, f)).map((f) => i + f)),
);

export function isPinyin(name: string): boolean {
  const s = name.normalize('NFC').toLowerCase();
  if (!/^[a-zü' -]+$/.test(s)) return false;
  return s.split(/[' -]+/).filter(Boolean).every(splits);
}

function splits(word: string): boolean {
  const ok: boolean[] = [true];
  for (let end = 1; end <= word.length; end++) {
    ok[end] = false;
    for (let len = 1; len <= 6 && len <= end; len++) {
      if (ok[end - len] && SYLLABLES.has(word.slice(end - len, end))) {
        ok[end] = true;
        break;
      }
    }
  }
  return ok[word.length];
}
