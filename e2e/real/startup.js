export const TREND_HEADER = 'date,version,ms';

export const STARTUP_BUDGET_MS = 5000;

export function trendLine(date, version, ms) {
  return `${date},${version},${Math.round(ms)}`;
}

export function startupBudget(envValue) {
  const ms = envValue === undefined ? NaN : Number(envValue);
  if (Number.isFinite(ms) && ms > 0) return { budget: ms, userSet: true };
  return { budget: STARTUP_BUDGET_MS, userSet: false };
}

export function startupVerdict(ms, budget, userSet) {
  if (ms <= budget) return 'ok';
  return userSet ? 'fail' : 'warn';
}

export function parseProcessStart(text) {
  const m = /(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d+))?([+-]\d{2}:?\d{2}|Z)?/.exec((text ?? '').trim());
  if (!m) return null;
  const frac = (m[2] ?? '').slice(0, 3).padEnd(3, '0');
  const at = Date.parse(`${m[1]}.${frac}${m[3] ?? ''}`);
  return Number.isFinite(at) ? at : null;
}
