import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render } from '@testing-library/svelte';
import Icon from './Icon.svelte';
import IconSprite from './IconSprite.svelte';
import IconTile from './IconTile.svelte';
import { ICONS, ICON_NAMES } from './icons';

afterEach(cleanup);

const REQUIRED = [
  'book', 'binder', 'doc', 'folder', 'script', 'person', 'place', 'item', 'research', 'collection',
  'codex', 'trash', 'settings', 'focus', 'chev', 'plus', 'more', 'restore', 'close',
  'history', 'search', 'snapshot', 'columns', 'replace',
  'lock', 'unlock', 'reroll', 'copy', 'star', 'dice',
  'bold', 'italic', 'heading', 'quote', 'link', 'format', 'compile',
  'image', 'note', 'paperclip',
];

function files(dir: string, ext: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path, ext) : path.endsWith(ext) ? [path] : [];
  });
}

describe('icon sprite', () => {
  it('has a <symbol> for every IconName, including the required set', () => {
    const { container } = render(IconSprite);
    const ids = [...container.querySelectorAll('symbol')].map((s) => s.id);
    expect(ids.sort()).toEqual(ICON_NAMES.map((n) => `i-${n}`).sort());
    for (const name of REQUIRED) expect(ids).toContain(`i-${name}`);
    for (const s of container.querySelectorAll('symbol')) {
      expect(s.getAttribute('viewBox')).toBe('0 0 16 16');
      expect(s.querySelector('path')?.getAttribute('d')).toMatch(/^M/);
    }
  });

  it('the spine tiles each have their own glyph (M6b review: Research was drawn as Search\'s magnifier)', () => {
    const spine = readFileSync(resolve(__dirname, '../binder/Spine.svelte'), 'utf8');
    const tiles = [...spine.matchAll(/<IconTile icon="(\w+)"[^>]*size="spine"/g)].map((m) => m[1] as keyof typeof ICONS);
    expect(tiles).toHaveLength(8);
    expect(new Set(tiles.map((n) => ICONS[n])).size, tiles.join(', ')).toBe(tiles.length);
  });

  it('Icon renders <use href="#i-…">, hidden from assistive tech', () => {
    const { container } = render(Icon, { name: 'settings', size: 15 });
    const svg = container.querySelector('svg')!;
    expect(svg.getAttribute('aria-hidden')).toBe('true');
    expect(svg.getAttribute('width')).toBe('15');
    expect(svg.querySelector('use')?.getAttribute('href')).toBe('#i-settings');
  });

  it('IconTile tints the tile with its ink', () => {
    const { container } = render(IconTile, { icon: 'folder', tint: 'kuchiba', size: 'spine' });
    const tile = container.querySelector('.ico')!;
    expect(tile.classList).toContain('c-kuchiba');
    expect(tile.classList).toContain('spine');
    expect(tile.querySelector('use')?.getAttribute('href')).toBe('#i-folder');
  });
});

describe('no emoji', () => {
  const EMOJI = /\p{Emoji_Presentation}|\p{Extended_Pictographic}️/u;
  const src = resolve(__dirname, '../../..');

  it('no .svelte file or locale string contains an emoji', () => {
    const offenders: string[] = [];
    for (const file of files(src, '.svelte')) {
      readFileSync(file, 'utf8')
        .split('\n')
        .forEach((line, i) => EMOJI.test(line) && offenders.push(`${file}:${i + 1}`));
    }
    for (const file of files(join(src, 'lib/i18n'), '.json')) {
      if (EMOJI.test(readFileSync(file, 'utf8'))) offenders.push(file);
    }
    expect(offenders).toEqual([]);
  });

  it('the check catches an emoji', () => {
    expect(EMOJI.test('Done \u{2705}')).toBe(true);
    expect(EMOJI.test('Scene break ⁂')).toBe(false);
  });
});
