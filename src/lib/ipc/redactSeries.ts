const REDACTED = '[redacted]';

const SERIES_ARG_KEYS = new Set([
  'bookPath',
  'destPath',
  'newPath',
  'title',
  'bookNumber',
  'dest_path',
  'book_number',
]);

const SERIES_RESULT_KEYS = new Set([
  'title',
  'series_title',
  'key',
  'custom_kind',
  'custom_kind_name',
  'calendar_name',
  'label',
  'kicker',
  'options',
  'path',
  'body',
  'summary',
  'aliases',
  'meta',
  'portrait',
  'book_title',
  'found_title',
  'dropped_family_links',
  'name',
  'family',
  'link',
  'entry',
  'doc_change',
  'durability_warnings',
  'partial_failure',
  'notes',
  'when_display',
  'when_end_display',
  'file_series',
  'file_series_number',
  'series',
  'series_number',
  'book_number',
  'last_known_title',
  'root',
  'logline',
  'synopsis',
]);

export function isSeriesCmd(cmd: string): boolean {
  return cmd.startsWith('series_') || cmd === 'project_regenerate_id';
}

function scrubSeriesValue(value: unknown, keys: ReadonlySet<string>): unknown {
  if (value == null || typeof value !== 'object') return value;
  if (Array.isArray(value)) return value.map((item) => scrubSeriesValue(item, keys));
  const rec = value as Record<string, unknown>;
  const out: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(rec)) {
    if (keys.has(k) && v != null) {
      out[k] = REDACTED;
    } else {
      out[k] = scrubSeriesValue(v, keys);
    }
  }
  return out;
}

export function redactSeriesArgs(cmd: string, args: Record<string, unknown>): Record<string, unknown> {
  if (!isSeriesCmd(cmd)) return args;
  return scrubSeriesValue(args, SERIES_ARG_KEYS) as Record<string, unknown>;
}

export function redactSeriesResult(cmd: string, result: unknown): unknown | null {
  if (!isSeriesCmd(cmd)) return null;
  return scrubSeriesValue(result, SERIES_RESULT_KEYS);
}
