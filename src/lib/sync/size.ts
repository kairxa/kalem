const UNITS = ['B', 'KB', 'MB', 'GB'] as const;

export function syncSizeText(bytes: number, gigabytes = (n: number) => `${n} GB`): string {
  if (bytes < 1_000) return `${bytes} B`;
  let unit = 1;
  let tenths = Math.round(bytes / 100);
  while (tenths >= 10_000 && unit < UNITS.length - 1) {
    unit += 1;
    tenths = Math.round(bytes / 1_000 ** unit * 10);
  }
  return UNITS[unit] === 'GB' ? gigabytes(tenths / 10) : `${tenths / 10} ${UNITS[unit]}`;
}
