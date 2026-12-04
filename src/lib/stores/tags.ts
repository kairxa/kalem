import { messages, t, type MessageKey } from '../i18n';
import type { TagDef } from '../ipc';

export type TagKind = 'status' | 'label';

export function tagName(def: TagDef, kind: TagKind): string {
  if (def.name) return def.name;
  const key = `${kind}.${def.id}`;
  return key in messages.en ? t(key as MessageKey) : def.id;
}

export function sameTag(a: string | null | undefined, b: string | null | undefined): boolean {
  const norm = (s: string) => s.toLowerCase().replace(/\s+/g, '');
  return a != null && b != null && norm(a) === norm(b);
}

export function findTag(defs: readonly TagDef[], id: string | null | undefined): TagDef | null {
  if (!id?.trim()) return null;
  return defs.find((d) => d.id === id) ?? defs.find((d) => sameTag(d.id, id)) ?? { id, name: null, color: 'nezumi' };
}
