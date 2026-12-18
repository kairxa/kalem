import type { PublishDeleteQuoteLinkOutcome } from '../ipc/types/PublishDeleteQuoteLinkOutcome';
import type { PublishQuoteLinkInput } from '../ipc/types/PublishQuoteLinkInput';
import type { PublishQuoteLinkItem } from '../ipc/types/PublishQuoteLinkItem';
import type { PublishQuoteLinkOutcome } from '../ipc/types/PublishQuoteLinkOutcome';
import type { PublishUiError } from '../ipc/types/PublishUiError';
import { toUiError } from './errorUtils';
import { publishErrorText, tp } from './i18n';
import { publishIpc } from './ipc';

function localizeQuoteError(err: PublishUiError, isDelete = false): PublishUiError {
  if (isDelete && err.code === 'invalid_state') {
    return { ...err, code: 'quote_link_legal_hold', message: tp('publish.err.quote_link_legal_hold') };
  }
  return { ...err, message: publishErrorText(err.code, err.message, err.chapter_titles) };
}

class PublishQuoteLinksStore {
  items = $state<PublishQuoteLinkItem[]>([]);
  loaded = $state(false);
  loading = $state(false);
  error = $state<PublishUiError | null>(null);
  revokingId = $state<string | null>(null);
  #epoch = 0;

  reset(): void {
    this.#epoch += 1;
    this.items = [];
    this.loaded = false;
    this.loading = false;
    this.error = null;
    this.revokingId = null;
  }

  async create(input: PublishQuoteLinkInput): Promise<PublishQuoteLinkOutcome> {
    const epoch = this.#epoch;
    try {
      const outcome = await publishIpc.createQuoteLink(input);
      if (epoch !== this.#epoch) return outcome;
      if (outcome.kind === 'created') {
        const next = outcome.result.item;
        const rest = this.items.filter((item) => item.quote_id !== next.quote_id);
        this.items = [next, ...rest];
        return outcome;
      }
      return { kind: 'error', error: localizeQuoteError(outcome.error) };
    } catch (err) {
      return { kind: 'error', error: toUiError(err) };
    }
  }

  async load(canLoad: boolean): Promise<void> {
    if (!canLoad) return;
    const epoch = this.#epoch;
    this.loading = true;
    this.error = null;
    try {
      const outcome = await publishIpc.listQuoteLinks();
      if (epoch !== this.#epoch) return;
      if (outcome.kind === 'loaded') {
        this.items = outcome.items;
        this.loaded = true;
      } else {
        this.error = localizeQuoteError(outcome.error);
      }
    } catch (err) {
      if (epoch !== this.#epoch) return;
      this.error = toUiError(err);
    } finally {
      if (epoch === this.#epoch) this.loading = false;
    }
  }

  async remove(quoteId: string): Promise<PublishDeleteQuoteLinkOutcome> {
    const epoch = this.#epoch;
    this.revokingId = quoteId;
    this.error = null;
    try {
      const outcome = await publishIpc.deleteQuoteLink(quoteId);
      if (epoch !== this.#epoch) return outcome;
      if (outcome.kind === 'deleted') {
        this.items = this.items.filter((item) => item.quote_id !== quoteId);
        return outcome;
      }
      const localized = localizeQuoteError(outcome.error, true);
      this.error = localized;
      return { kind: 'error', error: localized };
    } catch (err) {
      const error = toUiError(err);
      if (epoch === this.#epoch) this.error = error;
      return { kind: 'error', error };
    } finally {
      if (epoch === this.#epoch && this.revokingId === quoteId) {
        this.revokingId = null;
      }
    }
  }
}

export const publishQuoteLinks = new PublishQuoteLinksStore();
