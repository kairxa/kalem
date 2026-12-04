import type { FamilyPlan } from '../lib/ipc/types/FamilyPlan';
import type { GeneratedName } from '../lib/ipc/types/GeneratedName';
import type { IpcError } from '../lib/ipc/types/IpcError';

const invalid = (message: string): IpcError => ({ kind: 'invalid', message });

export function checkFamilyPlan(plan: FamilyPlan): void {
  if (!plan || typeof plan !== 'object' || !plan.person || !Array.isArray(plan.members)) throw `invalid args \`plan\` for command \`family_create\`: ${JSON.stringify(plan)}`;
  const { members } = plan;
  if (!members.length) throw invalid('a family needs at least one member');
  if (members.length > 30) throw invalid('at most 30 members');
  for (const g of [plan.person.name, ...members.map((m) => m.name)]) {
    if (!g || typeof g.display !== 'string' || !g.display.trim()) throw invalid('a name is blank');
  }
  for (const role of ['father', 'mother', 'spouse'] as const) {
    if (members.filter((m) => m.role === role).length > 1) throw invalid(`only one ${role}`);
  }
  const grand = members.filter((m) => m.role === 'grandparent');
  if (grand.some((m) => m.side !== 'paternal' && m.side !== 'maternal')) throw invalid('a grandparent needs a side');
  for (const side of ['paternal', 'maternal']) if (grand.filter((m) => m.side === side).length > 2) throw invalid(`at most two ${side} grandparents`);
}

export function sharedFamilyTexts(names: GeneratedName[]): Set<string> {
  const seen = new Map<string, number>();
  names.forEach((g, i) => {
    for (const t of new Set(g.parts.filter((x) => x.kind === 'family').map((x) => x.text.trim()))) {
      seen.set(t, (seen.get(t) ?? 0) + 1);
      void i;
    }
  });
  return new Set([...seen].filter(([, n]) => n > 1).map(([t]) => t));
}

const linkText = (l: { relation: string; of: string }) => `{ relation: ${l.relation}, of: ${l.of} }`;

export function appendFamilyLine(line: string, add: { relation: string; of: string }[]): string | null {
  const value = /^family:(.*)$/.exec(line)?.[1];
  if (value === undefined) return null;
  const comment = /\s+#.*$/.exec(value)?.[0] ?? '';
  const body = value.slice(0, value.length - comment.length).trimEnd();
  const open = body.trimStart();
  if (!open.startsWith('[') || !open.endsWith(']')) return null;
  const inner = open.slice(1, -1);
  const items = add.map(linkText).join(', ');
  const head = body.slice(0, body.length - 1);
  return inner.trim() ? `family:${head}, ${items}]${comment}` : `family:${head.trimEnd()}${items}]${comment}`;
}
