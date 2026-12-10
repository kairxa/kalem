import type { ComicFormat } from '../ipc/types/ComicFormat';

export function defaultComicMode(
  format: ComicFormat,
  focus: boolean,
  compactMobile: boolean,
  forceScript: boolean,
): 'script' | 'storyboard' {
  if (compactMobile || format === 'webtoon' || focus || forceScript) return 'script';
  return 'storyboard';
}
