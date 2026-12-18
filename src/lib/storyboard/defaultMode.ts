import type { ComicFormat } from '../ipc/types/ComicFormat';

export function defaultComicMode(
  format: ComicFormat,
  focus: boolean,
  forceScript: boolean,
): 'script' | 'storyboard' {
  if (format === 'webtoon' || focus || forceScript) return 'script';
  return 'storyboard';
}
