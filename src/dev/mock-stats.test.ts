import { describe, expect, it } from 'vitest';

import type { StatsSeries } from '../lib/ipc/types/StatsSeries';
import fixture from '../../src-tauri/tests/fixtures/contract/stats.json';
import { MockBackend, SAMPLE_LAPTOP_CSV, SAMPLE_ROOT, SAMPLE_TODAY } from './mock-backend';
import { statsSeries } from './mock-stats';

const offsetOf = (iso: string) => {
  const m = /([+-])(\d\d):(\d\d)$/.exec(iso)!;
  return (m[1] === '-' ? -1 : 1) * (Number(m[2]) * 60 + Number(m[3]));
};

describe('mock stats_series: contract cases (stats.json)', () => {
  for (const c of fixture.cases) {
    it(c.name, () => {
      const csvs = c.csv as Record<string, string>;
      expect(statsSeries(csvs, [], Date.parse(c.now), offsetOf(c.now), c.days)).toEqual(c.expect);
    });
  }
});

async function sample() {
  const b = new MockBackend(() => {}, { tzOffsetMin: 420 });
  await b.handle('project_open', { path: SAMPLE_ROOT });
  return b;
}

describe('mock stats_series: the backend', () => {
  it('rejects 0 and 367 days (stats.json › invalid_days)', async () => {
    const b = await sample();
    for (const days of fixture.invalid_days) await expect(b.handle('stats_series', { days })).rejects.toMatchObject({ kind: 'invalid' });
  });

  it('merges both devices of the sample: 30 days from the laptop, today from this device', async () => {
    const b = await sample();
    const s = (await b.handle('stats_series', { days: 30 })) as StatsSeries;
    expect(s.devices).toBe(2);
    expect(s.today).toBe('2026-10-22');
    expect(s.days).toHaveLength(30);
    expect(s.days[29]).toEqual({ date: '2026-10-22', ...SAMPLE_TODAY });
    expect(s.days.some((d) => d.words < 0)).toBe(true);
    expect(s.days.filter((d) => d.words === 0).length).toBeGreaterThan(2);
    expect(s.streak.current).toBe(3);
    expect(s.streak.longest).toBeGreaterThanOrEqual(5);
    expect(b.disk()[`.kalem/stats/${SAMPLE_LAPTOP_CSV}`]).toMatch(/^ts,doc_id,delta_chars,delta_words\n/);
  });

  it("includes this device's pending rows (not in the CSV yet)", async () => {
    const b = await sample();
    const id = b.findId('Kai Returns')!;
    const before = (await b.handle('stats_series', { days: 1 })) as StatsSeries;
    const csv = b.disk()['.kalem/stats/mock-device.csv'];
    const read = (await b.handle('doc_read', { id })) as { hash: string };
    await b.handle('doc_write', { id, body: 'Kai pulang ke Shiomi hari ini.\n', baseHash: read.hash });
    const after = (await b.handle('stats_series', { days: 1 })) as StatsSeries;
    expect(after.days[0].words - before.days[0].words).toBe(6);
    expect(b.disk()['.kalem/stats/mock-device.csv']).toBe(csv);
  });
});
