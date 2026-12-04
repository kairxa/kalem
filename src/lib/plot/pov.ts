import type { BinderNode, CodexEntry } from '../ipc';
import { foldName } from '../stores/codex.svelte';
import { displayValue } from '../stores/fields';
import type { SelectOption } from '../components/ui/select';

const POV_NONE = 'none';
const POV_RAW = 'text:';

export function povValue(node: BinderNode, list: readonly CodexEntry[]): { value: string; label: string } {
  const raw = displayValue(node.meta.pov).trim();
  if (!raw) return { value: POV_NONE, label: '—' };
  const byId = list.find((e) => e.id === raw);
  if (byId) return { value: byId.id, label: byId.title };
  const want = foldName(raw);
  const byName = list.find((e) => foldName(e.title) === want || e.aliases.some((a) => !a.disabled && foldName(a.text) === want));
  if (byName) return { value: byName.id, label: byName.title };
  return { value: POV_RAW + raw, label: raw };
}

export function povOptions(current: { value: string; label: string }, chars: readonly CodexEntry[]): SelectOption[] {
  const opts: SelectOption[] = [{ value: POV_NONE, label: '—' }, ...chars.map((e) => ({ value: e.id, label: e.title }))];
  if (current.value.startsWith(POV_RAW)) opts.push({ value: current.value, label: current.label });
  return opts;
}

export function povPatch(value: string): string | null | undefined {
  if (value.startsWith(POV_RAW)) return undefined;
  return value === POV_NONE ? null : value;
}
