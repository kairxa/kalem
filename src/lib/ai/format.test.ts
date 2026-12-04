import { afterEach, describe, expect, it } from 'vitest';
import { setLocale } from '../i18n';
import { approx, failureText, formatApprox, formatInt, formatSeconds, formatUsd, modelValue, parseModelValue, providerName, sendText } from './format';
import { AI_FAILURES } from './failures';
import en from './i18n/en.json';

afterEach(() => setLocale('en'));

describe('AI formats', () => {
  it('estimates keep two significant figures', () => {
    expect([0, 7, 99, 812, 3_060, 37_812, 52_000, 1_234_567].map(approx)).toEqual([0, 7, 99, 810, 3_100, 38_000, 52_000, 1_200_000]);
  });

  it('numbers follow the UI language', () => {
    expect(formatInt(200_000)).toBe('200,000');
    expect(formatApprox(37_812)).toBe('38,000');
    expect(formatSeconds(812)).toBe('0.8');
    expect(formatUsd(0.1234)).toBe('0.12');
    setLocale('id');
    expect(formatInt(200_000)).toBe('200.000');
    expect(formatApprox(37_812)).toBe('38.000');
    expect(formatSeconds(812)).toBe('0,8');
    expect(formatUsd(1.5)).toBe('1,50');
  });

  it('a cost below half a cent has no figure', () => {
    expect(formatUsd(0.004)).toBeNull();
    expect(formatUsd(0.005)).toBe('0.01');
  });

  it('model values are <provider>:<id>, split at the first colon', () => {
    expect(modelValue({ provider: 'ollama', model: 'llama3.2:latest' })).toBe('ollama:llama3.2:latest');
    expect(parseModelValue('ollama:llama3.2:latest')).toEqual({ provider: 'ollama', model: 'llama3.2:latest' });
    expect(parseModelValue('')).toBeNull();
    expect(parseModelValue('anthropic:')).toBeNull();
    expect(parseModelValue(':x')).toBeNull();
  });

  it('every failure, send and provider has its words', () => {
    for (const f of AI_FAILURES) expect(failureText(f)).toBe(en[`ai.failure.${f}` as keyof typeof en]);
    expect(sendText('scene_text')).toBe('The text of each scene');
    expect(providerName('gemini')).toBe('Google Gemini');
    expect(providerName('ollama')).toBe('Ollama (on this computer)');
  });
});
