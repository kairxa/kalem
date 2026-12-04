const isCjk = (c: number) =>
  (c >= 0x3400 && c <= 0x4dbf) || (c >= 0x4e00 && c <= 0x9fff) || (c >= 0xf900 && c <= 0xfaff) || (c >= 0x20000 && c <= 0x2fa1f) || (c >= 0x3040 && c <= 0x309f) || (c >= 0x30a0 && c <= 0x30ff) || (c >= 0xac00 && c <= 0xd7af);

export function tokens(s: string): number {
  let other = 0;
  let cjk = 0;
  for (const ch of s) {
    if (isCjk(ch.codePointAt(0)!)) cjk++;
    else other++;
  }
  return Math.ceil(other / 4) + cjk;
}
