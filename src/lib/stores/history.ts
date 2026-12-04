import type { CountUnit, CountsDelta, DiffOp, Version } from '../ipc';

export interface VersionDay {
  key: string;
  items: DayItem[];
}

type DayItem = { kind: 'snapshot'; version: Version } | { kind: 'fold'; key: string; versions: Version[] };

export function localDay(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 10);
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

export function groupVersions(versions: readonly Version[]): VersionDay[] {
  const days: VersionDay[] = [];
  for (const v of versions) {
    const key = localDay(v.at);
    let day = days[days.length - 1];
    if (!day || day.key !== key) days.push((day = { key, items: [] }));
    if (v.kind === 'snapshot') {
      day.items.push({ kind: 'snapshot', version: v });
      continue;
    }
    const last = day.items[day.items.length - 1];
    if (last?.kind === 'fold') last.versions.push(v);
    else day.items.push({ kind: 'fold', key: '', versions: [v] });
  }
  for (const day of days) {
    for (const item of day.items) if (item.kind === 'fold') item.key = `${day.key}:${item.versions[item.versions.length - 1].id}`;
  }
  return days;
}

export function foldOf(days: readonly VersionDay[], id: string | null): string | null {
  if (!id) return null;
  for (const day of days) {
    for (const item of day.items) if (item.kind === 'fold' && item.versions.some((v) => v.id === id)) return item.key;
  }
  return null;
}

export function visibleVersions(days: readonly VersionDay[], open: ReadonlySet<string>): Version[] {
  const out: Version[] = [];
  for (const day of days) {
    for (const item of day.items) {
      if (item.kind === 'snapshot') out.push(item.version);
      else if (open.has(item.key)) out.push(...item.versions);
    }
  }
  return out;
}

export function splitReplace(title: string | null): { find: string; repl: string } | null {
  if (!title) return null;
  const at = title.indexOf(' → ');
  return at < 0 ? null : { find: title.slice(0, at), repl: title.slice(at + 3) };
}

export function signed(delta: CountsDelta, unit: CountUnit, fmt: (n: number) => string): string {
  const n = delta[unit];
  if (n > 0) return `+${fmt(n)}`;
  if (n < 0) return `−${fmt(-n)}`;
  return `±${fmt(0)}`;
}

export function sides(ops: readonly DiffOp[]): { old: DiffOp[]; now: DiffOp[] } {
  return {
    old: ops.filter((op) => op.kind !== 'insert'),
    now: ops.filter((op) => op.kind !== 'delete'),
  };
}

function mergeOps(ops: readonly DiffOp[]): DiffOp[] {
  const out: DiffOp[] = [];
  for (const op of ops) {
    if (!op.text) continue;
    const prev = out[out.length - 1];
    if (prev && prev.kind === op.kind) prev.text += op.text;
    else out.push({ kind: op.kind, text: op.text });
  }
  return out;
}

export function cleanDiffOps(raw: readonly DiffOp[]): DiffOp[] {
  const merged = mergeOps(raw);
  const pending: DiffOp[] = [];
  for (let i = merged.length - 1; i >= 0; i--) pending.push(merged[i]);
  const out: DiffOp[] = [];

  const pushOut = (op: DiffOp) => {
    if (!op.text) return;
    const prev = out[out.length - 1];
    if (prev && prev.kind === op.kind) prev.text += op.text;
    else out.push(op);
  };

  const pushPending = (op: DiffOp) => {
    if (!op.text) return;
    const top = pending[pending.length - 1];
    if (top && top.kind === op.kind) top.text = op.text + top.text;
    else pending.push(op);
  };

  while (pending.length > 0) {
    pushOut(pending.pop()!);
    while (out.length >= 3) {
      const m = out.length;
      const left = out[m - 3];
      const mid = out[m - 2];
      const right = out[m - 1];
      if (mid.kind !== 'equal' || left.kind !== right.kind) break;
      const e = mid.text;
      const canRight = right.text.endsWith(e);
      const canLeft = left.text.startsWith(e);
      if (!canRight && !canLeft) break;
      const cut = right.text.length - e.length;
      const nextKind = pending[pending.length - 1]?.kind;
      const prevKind = out[m - 4]?.kind;
      const preferRight =
        canRight &&
        (!canLeft || (cut > 0 && /\s/.test(right.text[cut - 1])) || (nextKind === 'equal' && prevKind !== 'equal'));
      out.length -= 3;
      if (preferRight) {
        pushPending({ kind: 'equal', text: e });
        pushOut({ kind: left.kind, text: left.text + e + right.text.slice(0, cut) });
      } else {
        pushOut({ kind: 'equal', text: e });
        pushOut({ kind: left.kind, text: left.text.slice(e.length) + e + right.text });
      }
    }
  }
  return out;
}

const PARA_BREAK_G = /\r?\n(?:\r?\n)+/g;

interface TextSpan {
  start: number;
  end: number;
}

interface DiffAtom {
  kind: DiffOp['kind'];
  text: string;
  oldBreak: number;
  newBreak: number;
  oldStart: number;
  oldEnd: number;
  newStart: number;
  newEnd: number;
}

interface SideSeg {
  text: string;
  breakText: string;
  breakEnd: number;
}

function findBreaks(text: string): TextSpan[] {
  const spans: TextSpan[] = [];
  PARA_BREAK_G.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = PARA_BREAK_G.exec(text)) !== null) {
    spans.push({ start: m.index, end: m.index + m[0].length });
  }
  return spans;
}

function splitAtoms(ops: readonly DiffOp[], oldBreaks: readonly TextSpan[], newBreaks: readonly TextSpan[]): DiffAtom[] {
  const atoms: DiffAtom[] = [];
  let oldPos = 0;
  let newPos = 0;
  let ob = 0;
  let nb = 0;

  for (const op of ops) {
    let off = 0;
    const len = op.text.length;
    const hasOld = op.kind !== 'insert';
    const hasNew = op.kind !== 'delete';
    while (off < len) {
      while (hasOld && ob < oldBreaks.length && oldBreaks[ob].end <= oldPos) ob++;
      while (hasNew && nb < newBreaks.length && newBreaks[nb].end <= newPos) nb++;

      let step = len - off;
      let oldBreak = -1;
      let newBreak = -1;

      if (hasOld && ob < oldBreaks.length) {
        const b = oldBreaks[ob];
        if (oldPos < b.start) step = Math.min(step, b.start - oldPos);
        else {
          oldBreak = ob;
          step = Math.min(step, b.end - oldPos);
        }
      }
      if (hasNew && nb < newBreaks.length) {
        const b = newBreaks[nb];
        if (newPos < b.start) step = Math.min(step, b.start - newPos);
        else {
          newBreak = nb;
          step = Math.min(step, b.end - newPos);
        }
      }

      const text = op.text.slice(off, off + step);
      const nextOld = hasOld ? oldPos + step : oldPos;
      const nextNew = hasNew ? newPos + step : newPos;
      atoms.push({
        kind: op.kind,
        text,
        oldBreak,
        newBreak,
        oldStart: oldPos,
        oldEnd: nextOld,
        newStart: newPos,
        newEnd: nextNew,
      });
      off += step;
      oldPos = nextOld;
      newPos = nextNew;
    }
  }
  return atoms;
}

function breakAt(breaks: readonly TextSpan[], pos: number): number {
  let lo = 0;
  let hi = breaks.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const b = breaks[mid];
    if (pos < b.start) hi = mid - 1;
    else if (pos >= b.end) lo = mid + 1;
    else return mid;
  }
  return -1;
}

function splitSideSegs(atoms: readonly DiffAtom[], breaks: readonly TextSpan[], sideLen: number, side: 'old' | 'new'): SideSeg[] {
  const segs: SideSeg[] = [{ text: '', breakText: '', breakEnd: -1 }];
  for (const atom of atoms) {
    const idx = side === 'old' ? atom.oldBreak : atom.newBreak;
    const cur = segs[segs.length - 1];
    if (idx >= 0) {
      const end = breaks[idx].end;
      if (end < sideLen) {
        cur.breakText += atom.text;
        cur.breakEnd = end;
        segs.push({ text: '', breakText: '', breakEnd: -1 });
      } else {
        cur.text += atom.text;
      }
    } else {
      cur.text += atom.text;
    }
  }
  return segs;
}

export function paragraphRows(raw: readonly DiffOp[], opts?: { cleaned?: boolean }): DiffOp[][] {
  const ops = opts?.cleaned ? mergeOps(raw) : cleanDiffOps(raw);
  if (!ops.length) return [];

  let oldStr = '';
  let newStr = '';
  for (const op of ops) {
    if (op.kind !== 'insert') oldStr += op.text;
    if (op.kind !== 'delete') newStr += op.text;
  }

  const oldBreaks = findBreaks(oldStr);
  const newBreaks = findBreaks(newStr);
  const atoms = splitAtoms(ops, oldBreaks, newBreaks);

  const rows: DiffOp[][] = [];
  let row: DiffOp[] = [];
  let rowHasOld = false;
  let rowHasNew = false;

  const pushOp = (kind: DiffOp['kind'], text: string) => {
    if (!text) return;
    if (kind !== 'insert') rowHasOld = true;
    if (kind !== 'delete') rowHasNew = true;
    const prev = row[row.length - 1];
    if (prev && prev.kind === kind) prev.text += text;
    else row.push({ kind, text });
  };

  const flush = () => {
    if (row.length) rows.push(row);
    row = [];
    rowHasOld = false;
    rowHasNew = false;
  };

  const isAtEndOrTrailingNl = (str: string, pos: number) => pos >= str.length || /^\r?\n$/.test(str.slice(pos));

  const oldMidPara = (oldPos: number) => {
    if (!rowHasOld) return false;
    if (breakAt(oldBreaks, oldPos) >= 0) return false;
    return !isAtEndOrTrailingNl(oldStr, oldPos);
  };

  const newMidPara = (newPos: number) => {
    if (!rowHasNew) return false;
    if (breakAt(newBreaks, newPos) >= 0) return false;
    return !isAtEndOrTrailingNl(newStr, newPos);
  };

  for (let i = 0; i < atoms.length; ) {
    const atom = atoms[i];
    if (atom.kind === 'equal') {
      if (atom.oldBreak >= 0 && atom.newBreak >= 0) flush();
      else pushOp('equal', atom.text);
      i++;
      continue;
    }

    const delAtoms: DiffAtom[] = [];
    const insAtoms: DiffAtom[] = [];
    const hunkOldStart = atom.oldStart;
    const hunkNewStart = atom.newStart;
    let hunkOldEnd = hunkOldStart;
    let hunkNewEnd = hunkNewStart;
    while (i < atoms.length && atoms[i].kind !== 'equal') {
      const a = atoms[i];
      if (a.kind === 'delete') {
        delAtoms.push(a);
        hunkOldEnd = a.oldEnd;
      } else {
        insAtoms.push(a);
        hunkNewEnd = a.newEnd;
      }
      i++;
    }

    const delSegs = delAtoms.length ? splitSideSegs(delAtoms, oldBreaks, oldStr.length, 'old') : [];
    const insSegs = insAtoms.length ? splitSideSegs(insAtoms, newBreaks, newStr.length, 'new') : [];

    if (!delAtoms.length) {
      if (oldMidPara(hunkOldStart)) {
        for (const a of insAtoms) pushOp('insert', a.text);
      } else {
        for (const seg of insSegs) {
          if (seg.text) pushOp('insert', seg.text);
          if (seg.breakText) flush();
        }
      }
      continue;
    }

    if (!insAtoms.length) {
      if (newMidPara(hunkNewStart)) {
        for (const a of delAtoms) pushOp('delete', a.text);
      } else {
        for (const seg of delSegs) {
          if (seg.text) pushOp('delete', seg.text);
          if (seg.breakText) flush();
        }
      }
      continue;
    }

    if (delSegs.length > 1 && insSegs.length > 1) {
      pushOp('delete', delSegs[0].text);
      pushOp('insert', insSegs[0].text);
      flush();
      const delMid = delSegs.slice(1, -1);
      const insMid = insSegs.slice(1, -1);
      const midLen = Math.max(delMid.length, insMid.length);
      for (let k = 0; k < midLen; k++) {
        if (delMid[k]?.text) pushOp('delete', delMid[k].text);
        if (insMid[k]?.text) pushOp('insert', insMid[k].text);
        flush();
      }
      pushOp('delete', delSegs[delSegs.length - 1].text);
      pushOp('insert', insSegs[insSegs.length - 1].text);
      continue;
    }

    if (delSegs.length === 1 && insSegs.length > 1) {
      if (oldMidPara(hunkOldEnd) || (!rowHasOld && !isAtEndOrTrailingNl(oldStr, hunkOldEnd) && breakAt(oldBreaks, hunkOldEnd) < 0)) {
        for (const a of delAtoms) pushOp('delete', a.text);
        for (const a of insAtoms) pushOp('insert', a.text);
      } else {
        pushOp('delete', delSegs[0].text);
        for (const seg of insSegs) {
          if (seg.text) pushOp('insert', seg.text);
          if (seg.breakText) flush();
        }
      }
      continue;
    }

    if (insSegs.length === 1 && delSegs.length > 1) {
      if (newMidPara(hunkNewEnd) || (!rowHasNew && !isAtEndOrTrailingNl(newStr, hunkNewEnd) && breakAt(newBreaks, hunkNewEnd) < 0)) {
        for (const a of delAtoms) pushOp('delete', a.text);
        for (const a of insAtoms) pushOp('insert', a.text);
      } else {
        pushOp('insert', insSegs[0].text);
        for (const seg of delSegs) {
          if (seg.text) pushOp('delete', seg.text);
          if (seg.breakText) flush();
        }
      }
      continue;
    }

    pushOp('delete', delSegs[0].text);
    pushOp('insert', insSegs[0].text);
  }

  if (row.length) rows.push(row);
  return rows;
}

export function listMove(key: string, i: number, n: number): number | null {
  if (!n) return null;
  if (key === 'ArrowDown') return Math.min(n - 1, i + 1);
  if (key === 'ArrowUp') return Math.max(0, i - 1);
  if (key === 'Home') return 0;
  if (key === 'End') return n - 1;
  return null;
}
