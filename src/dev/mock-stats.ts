import type { DayStat } from '../lib/ipc/types/DayStat';
import type { StatsSeries } from '../lib/ipc/types/StatsSeries';

const DAY = 86_400_000;

export interface StatRow {
  date: string;
  words: number;
  chars: number;
}

function csvRows(csv: string): StatRow[] {
  const out: StatRow[] = [];
  for (const raw of csv.split('\n')) {
    const f = raw.replace(/\r$/, '').split(',');
    if (f.length !== 4 || !/^\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d)?([+-]\d\d:\d\d|Z)$/.test(f[0])) continue;
    if (!/^-?\d+$/.test(f[2].trim()) || !/^-?\d+$/.test(f[3].trim())) continue;
    out.push({ date: f[0].slice(0, 10), chars: Number(f[2]), words: Number(f[3]) });
  }
  return out;
}

function localDate(ms: number, offsetMin: number): string {
  return new Date(ms + offsetMin * 60_000).toISOString().slice(0, 10);
}

const addDays = (date: string, n: number) => new Date(Date.parse(`${date}T00:00:00Z`) + n * DAY).toISOString().slice(0, 10);

const csvDevice = (name: string): string => name.replace(/\.csv$/, '').split('.')[0];

export function statsSeries(csvs: Record<string, string>, pending: StatRow[], nowMs: number, offsetMin: number, days: number): StatsSeries {
  const sums = new Map<string, { words: number; chars: number }>();
  for (const r of [...Object.values(csvs).flatMap(csvRows), ...pending]) {
    const s = sums.get(r.date) ?? { words: 0, chars: 0 };
    s.words += r.words;
    s.chars += r.chars;
    sums.set(r.date, s);
  }
  const today = localDate(nowMs, offsetMin);
  const list: DayStat[] = [];
  for (let i = days - 1; i >= 0; i--) {
    const date = addDays(today, -i);
    const s = sums.get(date) ?? { words: 0, chars: 0 };
    list.push({ date, words: s.words, chars: s.chars });
  }
  const writing = (date: string) => {
    const s = sums.get(date);
    return !!s && (s.words > 0 || s.chars > 0);
  };
  let current = 0;
  let day = writing(today) ? today : addDays(today, -1);
  while (writing(day)) {
    current++;
    day = addDays(day, -1);
  }
  let longest = 0;
  for (const date of [...sums.keys()].filter(writing).sort()) {
    let run = 1;
    while (writing(addDays(date, -run))) run++;
    longest = Math.max(longest, run);
  }
  return { days: list, today, streak: { current, longest }, devices: new Set(Object.keys(csvs).map(csvDevice)).size };
}
