import { isMobileOs } from '../../platform';
import { urlOf } from '../../stores/research.svelte';

export type DragKind = 'files' | 'url';

export function dragKind(dt: DataTransfer | null | undefined): DragKind | null {
  if (!dt) return null;
  const types = [...dt.types];
  if (types.includes('Files')) return 'files';
  if (!isMobileOs() && types.includes('text/uri-list')) return 'url';
  return null;
}

export function droppedUrl(dt: DataTransfer | null | undefined): string | null {
  if (!dt) return null;
  return urlOf(dt.getData('text/uri-list')) ?? urlOf(dt.getData('text/plain'));
}
