import type { ComicFormat } from '../ipc/types/ComicFormat';

export function defaultComicMode(
  format: ComicFormat,
  focus: boolean,
  android: boolean,
  forceScript: boolean,
): 'script' | 'storyboard' {
  if (android || format === 'webtoon' || focus || forceScript) return 'script';
  return 'storyboard';
}
