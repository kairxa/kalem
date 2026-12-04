import { endpointNames } from './names.svelte';
import { intlTag } from '../i18n';
import { KalemError } from '../ipc';
import { ta, type AiMessageKey } from './i18n';
import type { AiFailure, AiModelRef, AiProviderId, AiSend } from './ipc';

const tag = intlTag;

export const formatInt = (n: number): string => new Intl.NumberFormat(tag(), { maximumFractionDigits: 0 }).format(n);

export function approx(n: number): number {
  if (n <= 0) return 0;
  const step = 10 ** Math.max(0, Math.floor(Math.log10(n)) - 1);
  return Math.round(n / step) * step;
}

export const formatApprox = (n: number): string => formatInt(approx(n));

export const formatSeconds = (ms: number): string =>
  new Intl.NumberFormat(tag(), { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(ms / 1000);

export function formatUsd(usd: number): string | null {
  if (usd < 0.005) return null;
  return new Intl.NumberFormat(tag(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(usd);
}

export const providerName = (id: AiProviderId): string => (id === 'custom' && endpointNames.custom) || ta(`ai.provider.${id}` as AiMessageKey);
export const failureText = (kind: AiFailure): string => ta(`ai.failure.${kind}` as AiMessageKey);
export const sendText = (send: AiSend): string => ta(`ai.send.${send}` as AiMessageKey);

export function errorText(e: unknown): string {
  switch (e instanceof KalemError ? e.kind : null) {
    case 'io':
      return ta('ai.error.io');
    case 'busy':
      return ta('ai.error.busy');
    case 'no_project':
      return ta('ai.error.noProject');
    case 'invalid':
      return ta('ai.error.invalid');
    default:
      return ta('ai.error.other');
  }
}

export const modelValue = (m: AiModelRef): string => `${m.provider}:${m.model}`;

export function parseModelValue(value: string): AiModelRef | null {
  const at = value.indexOf(':');
  if (at <= 0 || at === value.length - 1) return null;
  return { provider: value.slice(0, at) as AiProviderId, model: value.slice(at + 1) };
}
