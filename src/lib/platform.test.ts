import { describe, expect, it } from 'vitest';

import en from './i18n/en.json';
import { isMobileOs, needsAndroidWebViewUpdate, osOf, setShortcutRewrite, shortcutsFor, usesMacShortcuts } from './platform';
import { macShortcuts } from './platform-mac';

describe('platform', () => {
  it('detects desktop and mobile OSes including iPhone, iPhone Duo, and iPadOS', () => {
    expect(osOf('MacIntel')).toBe('mac');
    expect(osOf('Win32')).toBe('win');
    expect(osOf('Linux x86_64')).toBe('linux');
    expect(osOf('Linux armv8l', 'Mozilla/5.0 (Linux; Android 16; wv) Chrome/125.0.6422.35')).toBe('android');
    expect(osOf('', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 14_5)')).toBe('mac');
    expect(osOf('iPhone', 'Mozilla/5.0 (iPhone; CPU iPhone OS 27_0 like Mac OS X) AppleWebKit/605.1.15')).toBe('ios');
    expect(osOf('iPad', 'Mozilla/5.0 (iPad; CPU OS 27_0 like Mac OS X) AppleWebKit/605.1.15')).toBe('ios');
    expect(osOf('MacIntel', 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15', 5)).toBe('ios');
    expect(isMobileOs('android')).toBe(true);
    expect(isMobileOs('ios')).toBe(true);
    expect(isMobileOs('mac')).toBe(false);
    expect(usesMacShortcuts('mac')).toBe(true);
    expect(usesMacShortcuts('ios')).toBe(true);
    expect(usesMacShortcuts('android')).toBe(false);
  });

  it('identifies the WebView versions below the EditContext floor', () => {
    expect(needsAndroidWebViewUpdate('Mozilla/5.0 (Linux; Android 16; wv) Chrome/125.0.6422.35')).toBe(true);
    expect(needsAndroidWebViewUpdate('Mozilla/5.0 (Linux; Android 16; wv) Chrome/126.0.6478.50')).toBe(false);
    expect(needsAndroidWebViewUpdate('Mozilla/5.0')).toBe(false);
  });

  it('writes shortcuts as macOS does: glyphs in the order ⌃⌥⇧⌘', () => {
    expect(macShortcuts('Ctrl B')).toBe('⌘B');
    expect(macShortcuts('Ctrl Shift S')).toBe('⇧⌘S');
    expect(macShortcuts('Ctrl Alt 1')).toBe('⌥⌘1');
    expect(macShortcuts('Ctrl Shift >')).toBe('⇧⌘>');
    expect(macShortcuts('Contents (Ctrl+\\)')).toBe('Contents (⌘\\)');
    expect(macShortcuts('Search the project (Ctrl+Shift+F)')).toBe('Search the project (⇧⌘F)');
    expect(macShortcuts('Focus mode (Ctrl+.)')).toBe('Focus mode (⌘.)');
    expect(macShortcuts('Nothing to change here')).toBe('Nothing to change here');
  });

  it('labels change only once the macOS rules are installed (main.ts does that on a Mac only)', () => {
    expect(shortcutsFor('Ctrl B')).toBe('Ctrl B');
    setShortcutRewrite(macShortcuts);
    expect(shortcutsFor('Ctrl B')).toBe('⌘B');
    setShortcutRewrite((t) => t);
  });

  it('no app string that names Ctrl is left with "Ctrl" on macOS', () => {
    const left = Object.entries(en as Record<string, string>)
      .filter(([, v]) => v.includes('Ctrl'))
      .filter(([, v]) => macShortcuts(v).includes('Ctrl'));
    expect(left).toEqual([]);
  });
});
