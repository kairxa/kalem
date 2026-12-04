import type { GateTest } from './gate-reporter';

const escape = (part: string) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

export function riskOrder(tests: GateTest[], changed: Set<string>, affected: Set<string>) {
  const files = new Map<string, GateTest[]>();
  for (const test of tests) {
    const key = `${test.project}\0${test.file}`;
    const group = files.get(key) ?? [];
    group.push(test);
    files.set(key, group);
  }

  const phases = ['changed', 'affected', 'rest'].map((name) => ({
    name, tests: [] as GateTest[], patterns: [] as string[],
  }));
  for (const group of files.values()) {
    const location = escape(`${group[0].project} ${group[0].file}`);
    const edited = group.filter((test) => changed.has(test.id));
    const later = phases[affected.has(group[0].file) ? 1 : 2];

    if (edited.length === 0 || edited.length === group.length) {
      const phase = edited.length ? phases[0] : later;
      phase.tests.push(...group);
      phase.patterns.push(`${location} `);
      continue;
    }
    for (const test of group) {
      const phase = changed.has(test.id) ? phases[0] : later;
      phase.tests.push(test);
      const titles = test.titles.map((title) => ` ${escape(title)}(?: @\\S+)*`).join('');
      phase.patterns.push(`${location}${titles}$`);
    }
  }
  return phases.filter((phase) => phase.tests.length > 0);
}
