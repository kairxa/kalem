<script lang="ts">
  import { autosize } from '../actions/autosize';
  import type { CommentInfo, FootnoteInfo } from '../editor/dialect/state';
  import { t } from '../i18n';
  import Icon from '../components/ui/Icon.svelte';
  import type { MobileCommentDraft } from './hooks.svelte';
  import { clipQuote } from './marginLeader';

  export type MarginNoteItem =
    | { kind: 'comment'; at: number; id: string; c: CommentInfo }
    | { kind: 'footnote'; at: number; id: string; f: FootnoteInfo };

  interface Props {
    inWrite: boolean;
    sceneDrafts: readonly MobileCommentDraft[];
    items: readonly MarginNoteItem[];
    highlightId: string | null;
    quoteFor: (item: MarginNoteItem) => { lead: string; mark: string; sup?: number };
    onResumeDraft: (draft: MobileCommentDraft) => void;
    onJumpTo: (pos: number, id: string) => void;
    onFocusNote: (id: string) => void;
    onUpdateComment: (id: string, value: string) => void;
    onResolveComment: (id: string) => void;
    onUpdateFootnote: (label: string, value: string) => void;
    onRemoveFootnote: (label: string) => void;
  }

  let {
    inWrite,
    sceneDrafts,
    items,
    highlightId,
    quoteFor,
    onResumeDraft,
    onJumpTo,
    onFocusNote,
    onUpdateComment,
    onResolveComment,
    onUpdateFootnote,
    onRemoveFootnote,
  }: Props = $props();
</script>

{#if sceneDrafts.length && inWrite}
  <div class="m-drafts" data-testid="mobile-margin-drafts">
    {#each sceneDrafts as draft (draft.draftId)}
      <div
        class="m-draft-row"
        class:comment={draft.kind === 'comment'}
        data-testid="mobile-margin-draft"
        data-draft-id={draft.draftId}
      >
        <div class="m-draft-info">
          <span class="m-draft-tag">
            <span class="m-draft-kind">{draft.kind === 'footnote' ? t('mobile.footnoteDraft') : t('mobile.commentDraft')}</span>{#if draft.quote}<span class="m-draft-sep" aria-hidden="true">·</span><span class="m-draft-q">“{clipQuote(draft.quote, 28)}”</span>{/if}
          </span>
          <span class="m-draft-preview">{draft.text}</span>
        </div>
        <button
          type="button"
          class="m-draft-btn"
          data-testid="mobile-resume-draft"
          onclick={() => onResumeDraft(draft)}
        >
          {t('mobile.resumeDraft')}
        </button>
      </div>
    {/each}
  </div>
{/if}

{#if items.length}
  <div class="m-notes" data-testid="mobile-margin-notes">
    {#each items as item (item.id)}
      {@const q = quoteFor(item)}
      {#if item.kind === 'comment'}
        <article
          class="m-note comment"
          class:hot={highlightId === item.id}
          data-note-id={item.id}
          data-testid="mobile-note-comment"
        >
          <div class="m-nhead">
            <button type="button" class="m-nkind" onclick={() => onJumpTo(item.at, item.id)}>
              {t('note.comment')}
            </button>
            <button
              type="button"
              class="m-nact"
              data-testid="mobile-note-resolve"
              onclick={() => onResolveComment(item.id)}
            >
              <span aria-hidden="true">✓</span>{t('note.resolve')}
            </button>
          </div>
          {#if q.mark}
            <p class="m-nquote"><mark>{q.mark}</mark></p>
          {/if}
          <textarea
            class="m-ninput"
            rows="1"
            use:autosize={item.c.text}
            value={item.c.text}
            aria-label={t('note.commentText')}
            placeholder={t('note.commentPlaceholder')}
            onfocus={() => onFocusNote(item.id)}
            oninput={(e) => onUpdateComment(item.id, e.currentTarget.value)}
          ></textarea>
        </article>
      {:else}
        <article
          class="m-note footnote"
          class:hot={highlightId === item.id}
          data-note-id={item.id}
          data-testid="mobile-note-footnote"
        >
          <div class="m-nhead">
            <button type="button" class="m-nkind fn" onclick={() => onJumpTo(item.at, item.id)}>
              {t('note.footnote')} {item.f.number}
            </button>
            <button
              type="button"
              class="m-nact"
              aria-label={t('note.footnoteDelete', { n: item.f.number })}
              data-testid="mobile-note-delete"
              onclick={() => onRemoveFootnote(item.f.label)}
            >
              <Icon name="trash" size={13} />
            </button>
          </div>
          {#if q.mark}
            <p class="m-nquote fn">{q.lead}<mark>{q.mark}{#if q.sup}<sup>{q.sup}</sup>{/if}</mark></p>
          {/if}
          <textarea
            class="m-ninput"
            rows="1"
            use:autosize={item.f.text}
            value={item.f.text}
            aria-label={t('note.footnote')}
            placeholder={t('note.footnotePlaceholder')}
            onfocus={() => onFocusNote(item.id)}
            oninput={(e) => onUpdateFootnote(item.f.label, e.currentTarget.value)}
          ></textarea>
        </article>
      {/if}
    {/each}
  </div>
{:else if !sceneDrafts.length}
  <p class="m-empty">{t('mobile.noNotes')}</p>
{/if}

<style>
  .m-drafts {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 8px;
  }
  .m-draft-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-lg);
    background: color-mix(in oklch, var(--akari) 8%, transparent);
  }
  .m-draft-row.comment {
    background: color-mix(in oklch, var(--shu) 8%, transparent);
  }
  .m-draft-info {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: 2px;
  }
  .m-draft-tag {
    display: flex;
    align-items: baseline;
    gap: 5px;
    min-width: 0;
    color: var(--akari);
  }
  .m-draft-kind {
    flex: none;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .m-draft-sep {
    flex: none;
    font-size: 11px;
    color: var(--ink-3);
  }
  .m-draft-q {
    font-family: var(--serif);
    font-size: 12px;
    letter-spacing: 0;
    text-transform: none;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-draft-row.comment .m-draft-tag {
    color: var(--shu);
  }
  .m-draft-preview {
    font-size: 13px;
    color: var(--ink-2);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .m-draft-btn {
    position: relative;
    flex: none;
    height: 32px;
    min-height: 32px;
    padding: 0 12px;
    border-radius: var(--radius-btn);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    font-size: 12px;
    color: var(--ink);
    white-space: nowrap;
  }
  .m-draft-btn::before {
    content: '';
    position: absolute;
    inset: -7px -4px;
  }
  .m-draft-row.comment .m-draft-btn {
    border-color: color-mix(in oklch, var(--shu) 55%, transparent);
  }
  .m-notes {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .m-note {
    position: relative;
    padding: 6px 0 10px;
    border-bottom: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .m-note:last-child {
    border-bottom: 0;
    padding-bottom: 2px;
  }
  .m-nhead {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    height: 26px;
    margin-bottom: 2px;
  }
  .m-nkind {
    position: relative;
    height: 26px;
    min-height: 26px;
    display: inline-flex;
    align-items: center;
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--shu);
  }
  .m-nkind::after {
    content: '';
    position: absolute;
    inset: -9px -4px;
  }
  .m-nkind.fn {
    color: var(--akari);
  }
  .m-nact {
    position: relative;
    height: 26px;
    min-height: 26px;
    min-width: 44px;
    padding: 0 8px;
    margin-right: -8px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .m-nact::after {
    content: '';
    position: absolute;
    inset: -9px -4px;
  }
  .m-nquote {
    margin: 0;
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .m-nquote mark {
    background: color-mix(in oklch, var(--shu) 18%, transparent);
    color: inherit;
    padding: 1px 4px;
    border-radius: 2px;
  }
  .m-nquote.fn mark {
    background: color-mix(in oklch, var(--akari) 16%, transparent);
  }
  .m-ninput {
    width: 100%;
    padding: 4px 0;
    border: 0;
    border-bottom: 1px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--ink);
    font-family: var(--sans);
    font-size: 14px;
    line-height: 1.5;
    resize: none;
  }
  .m-ninput:focus {
    border-bottom-color: var(--akari);
  }
  .m-ninput:focus:not(:focus-visible) {
    outline: none;
  }
  .m-ninput:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .m-empty {
    margin: 4px 0;
    font-size: 13px;
    color: var(--ink-3);
  }
</style>
