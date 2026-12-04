const SYNC_STATE_RE = /^[a-z0-9_]+:[a-z0-9_]+$/;
const MAX_STATES = 20;

let reader: (() => string[]) | null = null;

export function registerReportSyncStates(fn: () => string[]): () => void {
  reader = fn;
  return () => {
    if (reader === fn) reader = null;
  };
}

export function readReportSyncStates(): string[] {
  if (!reader) return [];
  const out: string[] = [];
  for (const token of reader()) {
    if (SYNC_STATE_RE.test(token) && token.length <= 80 && !out.includes(token)) {
      out.push(token);
      if (out.length >= MAX_STATES) break;
    }
  }
  return out;
}
