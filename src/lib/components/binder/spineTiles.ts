import { SvelteSet } from 'svelte/reactivity';
import type { IconName } from '../ui/icons';

export interface SpineTile {
  id: string;
  label: () => string;
  icon: IconName;
  tint: string;
  expanded: () => boolean;
  controls?: string;
  run: (button: HTMLElement) => void;
}

const tiles = new SvelteSet<SpineTile>();

export const spineTiles = (): SpineTile[] => [...tiles];

export function registerSpineTile(t: SpineTile): () => void {
  tiles.add(t);
  return () => void tiles.delete(t);
}
