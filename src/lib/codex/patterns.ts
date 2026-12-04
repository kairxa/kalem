import type { AliasCase } from '../ipc/types/AliasCase';
import type { CodexPattern } from '../ipc/types/CodexPattern';
import type { Alias } from '../ipc/types/Alias';

export interface PatternSource {
  id: string;
  title: string;
  aliases: Alias[];
  link?: boolean;
}

const MACRON_FREE: Record<string, string> = { ā: 'a', ē: 'e', ī: 'i', ō: 'o', ū: 'u', Ā: 'A', Ē: 'E', Ī: 'I', Ō: 'O', Ū: 'U' };
const MACRON_LONG: Record<string, string> = { ā: 'aa', ē: 'ee', ī: 'ii', ō: 'ou', ū: 'uu', Ā: 'Aa', Ē: 'Ee', Ī: 'Ii', Ō: 'Ou', Ū: 'Uu' };
const MACRONS = /[āēīōūĀĒĪŌŪ]/g;

const Source = { Title: 0, Alias: 1, TitleVariant: 2, AliasVariant: 3 } as const;
type Source = (typeof Source)[keyof typeof Source];

const CASE_RANK: Record<AliasCase, number> = { sensitive: 0, auto: 1, insensitive: 2 };

export function cleanText(text: string): string {
  return text.normalize('NFC').trim().replace(/\s+/gu, ' ');
}

export function variants(text: string): string[] {
  if (!/[āēīōūĀĒĪŌŪ]/.test(text)) return [text];
  return [text, text.replace(MACRONS, (c) => MACRON_FREE[c]), text.replace(MACRONS, (c) => MACRON_LONG[c])];
}

interface Candidate extends CodexPattern {
  source: Source;
}

function comparePatterns(a: CodexPattern, b: CodexPattern): number {
  return (
    b.text.length - a.text.length ||
    CASE_RANK[a.case] - CASE_RANK[b.case] ||
    (a.text < b.text ? -1 : a.text > b.text ? 1 : 0) ||
    (a.entry_id < b.entry_id ? -1 : a.entry_id > b.entry_id ? 1 : 0)
  );
}

export function buildPatterns(entries: readonly PatternSource[]): CodexPattern[] {
  const best = new Map<string, Candidate>();
  const offer = (c: Candidate) => {
    if ([...c.text].length < 2) return;
    const old = best.get(c.text);
    if (
      !old ||
      c.source - old.source < 0 ||
      (c.source === old.source && (c.entry_id < old.entry_id || (c.entry_id === old.entry_id && CASE_RANK[c.case] < CASE_RANK[old.case])))
    ) {
      best.set(c.text, c);
    }
  };
  for (const e of entries) {
    if (e.link === false) continue;
    const sources: { text: string; case: AliasCase; title: boolean }[] = [
      { text: e.title, case: 'auto', title: true },
      ...e.aliases.filter((a) => !a.disabled).map((a) => ({ text: a.text, case: a.case, title: false })),
    ];
    for (const s of sources) {
      const text = cleanText(s.text);
      if (!text) continue;
      variants(text).forEach((v, i) => {
        const source = s.title ? (i === 0 ? Source.Title : Source.TitleVariant) : i === 0 ? Source.Alias : Source.AliasVariant;
        offer({ entry_id: e.id, text: v, case: s.case, source });
      });
    }
  }
  return [...best.values()].map(({ entry_id, text, case: c }) => ({ entry_id, text, case: c })).sort(comparePatterns);
}
