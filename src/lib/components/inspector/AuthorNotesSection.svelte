<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { autosize } from '../../actions/autosize';
  import { t } from '../../i18n';
  import type { BinderNode } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import Icon from '../ui/Icon.svelte';

  let { node }: { node: BinderNode } = $props();

  const uid = $props.id();
  const MAX_CHARS = 4000;

  const hidden = $derived(node.kind !== 'doc' || node.doc_type === 'comic');
  let expanded = $state(false);
  let before = $state('');
  let after = $state('');
  let beforeDirty = false;
  let afterDirty = false;
  let trackedId = '';
  let trackedBefore: string | undefined = undefined;
  let trackedAfter: string | undefined = undefined;

  function saveFor(id: string, field: 'before' | 'after', value: string, prev: string | null | undefined) {
    if (!id) return;
    const trimmed = value.replace(/\r\n?/g, '\n');
    const clean = trimmed.trim() ? trimmed : null;
    const prevClean = prev?.trim() ? prev : null;
    if (clean === prevClean) return;
    const patch = field === 'before' ? { author_note_before: clean } : { author_note_after: clean };
    void binder.setMeta(id, patch);
  }

  function flushPrevScene(prevId: string) {
    if (beforeDirty) {
      beforeDirty = false;
      saveFor(prevId, 'before', before, trackedBefore);
    }
    if (afterDirty) {
      afterDirty = false;
      saveFor(prevId, 'after', after, trackedAfter);
    }
  }

  $effect(() => {
    const curId = node.id;
    const curBefore = node.author_note_before ?? '';
    const curAfter = node.author_note_after ?? '';
    untrack(() => {
      if (trackedId && trackedId !== curId) {
        flushPrevScene(trackedId);
        trackedId = curId;
        trackedBefore = node.author_note_before ?? undefined;
        trackedAfter = node.author_note_after ?? undefined;
        before = curBefore;
        after = curAfter;
        expanded = Boolean(curBefore || curAfter);
        return;
      }
      const hadAny = Boolean(trackedBefore || trackedAfter);
      if (!trackedId) {
        trackedId = curId;
        expanded = Boolean(curBefore || curAfter);
      } else if (!hadAny && (curBefore || curAfter)) {
        expanded = true;
      }
      trackedBefore = node.author_note_before ?? undefined;
      trackedAfter = node.author_note_after ?? undefined;
      if (!beforeDirty) before = curBefore;
      if (!afterDirty) after = curAfter;
    });
  });

  function flushBefore() {
    if (!beforeDirty) return;
    beforeDirty = false;
    saveFor(node.id, 'before', before, trackedBefore);
    trackedBefore = before.trim() ? before : undefined;
  }

  function flushAfter() {
    if (!afterDirty) return;
    afterDirty = false;
    saveFor(node.id, 'after', after, trackedAfter);
    trackedAfter = after.trim() ? after : undefined;
  }

  onDestroy(() => {
    if (beforeDirty && trackedId) {
      beforeDirty = false;
      saveFor(trackedId, 'before', before, trackedBefore);
    }
    if (afterDirty && trackedId) {
      afterDirty = false;
      saveFor(trackedId, 'after', after, trackedAfter);
    }
  });
</script>

{#if !hidden}
  <section class="part notes" data-testid="author-notes-section">
    <button
      type="button"
      class="notes-tog"
      class:open={expanded}
      data-testid="author-notes-toggle"
      aria-expanded={expanded}
      aria-controls="{uid}-notes"
      onclick={() => (expanded = !expanded)}
    >
      <Icon name="chev" size={8} class="chev" />
      <span>{t('authorNotes.heading')}</span>
    </button>
    {#if expanded}
      <div class="notes-body" id="{uid}-notes" data-testid="author-notes-body">
        <p class="notes-hint">{t('authorNotes.hint')}</p>
        <div class="note-field">
          <label class="nh" for="{uid}-before">{t('authorNotes.before')}</label>
          <textarea
            id="{uid}-before"
            rows={2}
            maxlength={MAX_CHARS}
            bind:value={before}
            use:autosize={before}
            placeholder={t('authorNotes.beforePlaceholder')}
            data-testid="author-note-before"
            oninput={() => (beforeDirty = true)}
            onblur={flushBefore}
          ></textarea>
        </div>
        <div class="note-field">
          <label class="nh" for="{uid}-after">{t('authorNotes.after')}</label>
          <textarea
            id="{uid}-after"
            rows={2}
            maxlength={MAX_CHARS}
            bind:value={after}
            use:autosize={after}
            placeholder={t('authorNotes.afterPlaceholder')}
            data-testid="author-note-after"
            oninput={() => (afterDirty = true)}
            onblur={flushAfter}
          ></textarea>
        </div>
      </div>
    {/if}
  </section>
{/if}

<style>
  .notes {
    border-top: 1px solid var(--line-soft);
    padding-top: 10px;
  }
  .notes-tog {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 4px;
    margin-left: -4px;
    border-radius: var(--radius-sm);
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .notes-tog:hover,
  .notes-tog.open {
    color: var(--ink-2);
  }
  .notes-tog:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .notes-tog :global(.chev) {
    transition: transform 0.16s ease;
  }
  .notes-tog.open :global(.chev) {
    transform: rotate(90deg);
  }
  .notes-body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 8px;
  }
  .notes-hint {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .note-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .nh {
    font-size: 11px;
    letter-spacing: 0.05em;
    color: var(--ink-3);
  }
  textarea {
    width: 100%;
    min-height: 44px;
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
    line-height: 1.45;
    resize: none;
  }
  textarea:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    border-color: var(--akari);
  }
  @media (pointer: coarse) {
    .notes-tog {
      min-height: 44px;
      padding: 8px 6px;
    }
  }
</style>
