<script lang="ts">
  import { onMount } from 'svelte';
  import { entryKey } from '../../codex/kinds';
  import type { EditorSelection, Text } from '@codemirror/state';
  import type { EditorView } from '@codemirror/view';
  import { caretMention, mentionAt, onCaretMention, setMarginShows, type CaretMention } from '../../editor/extensions/codex';
  import { editorView } from '../../editor/codemirror';
  import { t } from '../../i18n';
  import { assets } from '../../stores/assets.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { notes } from '../../stores/notes.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import MarginNote from '../margin/MarginNote.svelte';
  import CodexPortrait from './CodexPortrait.svelte';
  import { startHoverIntent } from './hoverIntent';
  import { openEntry } from './open';

  const POINTER_GRACE_MS = 400;

  let caret = $state.raw<CaretMention | null>(null);
  let pointer = $state.raw<CaretMention | null>(null);
  const mention = $derived(pointer ?? caret);
  const entry = $derived(mention ? codex.find(mention.entryId) : null);
  let last: { entry: NonNullable<typeof entry>; mention: CaretMention } | null = null;
  const card = $derived.by(() => (entry && mention ? (last = { entry, mention }) : last));

  const found = $derived(pointer ? codex.mentions[pointer.entryId] : undefined);
  const appears = $derived(
    !found ? null : found.length === 0 ? t('codex.appearsCount0') : found.length === 1 ? t('codex.appearsCount1') : t('codex.appearsCount', { n: formatNumber(found.length) }),
  );
  $effect(() => {
    if (pointer) void codex.ensureMentions(pointer.entryId);
  });

  function shown(): boolean {
    const note = headEl?.isConnected ? headEl.closest('.note') : null;
    return !!note && note.classList.contains('placed') && !note.classList.contains('hidden') && note.getClientRects().length > 0 && getComputedStyle(note).visibility !== 'hidden';
  }

  const sameMention = (a: CaretMention | null, b: CaretMention | null) => a === b || (!!a && !!b && a.entryId === b.entryId && a.from === b.from && a.to === b.to && a.line === b.line);

  let pointerAt: { sel: EditorSelection; doc: Text } | null = null;
  let grace: ReturnType<typeof setTimeout> | undefined;
  let intent: { m: CaretMention; cancel: () => void } | null = null;
  let headEl = $state<HTMLElement>();

  const onCard = () => !!headEl?.isConnected && !!headEl.closest('.note')?.matches(':hover');

  function dropIntent(): void {
    intent?.cancel();
    intent = null;
  }

  function setPointer(m: CaretMention | null, view?: EditorView): void {
    clearTimeout(grace);
    grace = undefined;
    pointerAt = m && view ? { sel: view.state.selection, doc: view.state.doc } : null;
    if (!sameMention(m, pointer)) pointer = m;
  }

  function releasePointer(): void {
    clearTimeout(grace);
    grace = setTimeout(() => {
      grace = undefined;
      if (!onCard()) setPointer(null);
    }, POINTER_GRACE_MS);
  }

  function pointed(view: EditorView, mark: HTMLElement, e: MouseEvent): CaretMention | null {
    const pos = view.posAtCoords({ x: e.clientX, y: e.clientY });
    const m = pos === null ? null : mentionAt(view, pos);
    if (m && m.entryId === mark.dataset.entryId) return m;
    try {
      return mentionAt(view, view.posAtDOM(mark));
    } catch {
      return null;
    }
  }

  function marks(): Element[] {
    const view = editorView();
    if (!view || !mention || mention.to > view.state.doc.length) return [];
    try {
      const at = view.domAtPos(mention.from + 1).node;
      const line = (at instanceof Element ? at : at.parentElement)?.closest('.cm-line');
      return line ? [...line.querySelectorAll(`.cm-codex-mention[data-entry-id="${CSS.escape(mention.entryId)}"]`)] : [];
    } catch {
      return [];
    }
  }

  $effect(() => {
    void editorSession.activeId;
    void codex.entries;
    const raf = requestAnimationFrame(() => {
      const view = editorView();
      const m = view ? caretMention(view) : null;
      if (!sameMention(m, caret)) caret = m;
      if (pointer && (!view || view.state.doc !== pointerAt?.doc)) setPointer(null);
    });
    return () => cancelAnimationFrame(raf);
  });

  onMount(() => {
    const unshows = setMarginShows((id) => entry?.id === id && shown());
    const off = onCaretMention((view, m) => {
      if (!sameMention(m, caret)) caret = m;
      if (pointer && (view.state.selection !== pointerAt?.sel || view.state.doc !== pointerAt?.doc)) setPointer(null);
    });
    const content = editorView()?.contentDOM;
    const over = (e: MouseEvent) => {
      const mark = (e.target as Element).closest?.('.cm-codex-mention') as HTMLElement | null;
      const view = editorView();
      if (!mark || !view) return;
      const m = pointed(view, mark, e);
      if (!m) return;
      if (!pointer || sameMention(m, pointer)) {
        dropIntent();
        setPointer(m, view);
        return;
      }
      if (intent && sameMention(intent.m, m)) return;
      dropIntent();
      const doc = view.state.doc;
      const armed = startHoverIntent(m, (rested) => {
        intent = null;
        if (view.state.doc === doc) setPointer(rested, view);
      });
      intent = { m, cancel: armed.cancel };
    };
    const out = (e: MouseEvent) => {
      if (!(e.target as Element).closest?.('.cm-codex-mention')) return;
      if ((e.relatedTarget as Element | null)?.closest?.('.cm-codex-mention')) return;
      dropIntent();
      if (pointer) releasePointer();
    };
    content?.addEventListener('mouseover', over);
    content?.addEventListener('mouseout', out);
    return () => {
      unshows();
      off();
      clearTimeout(grace);
      dropIntent();
      content?.removeEventListener('mouseover', over);
      content?.removeEventListener('mouseout', out);
    };
  });
</script>

{#if entry && mention && card && (pointer || !notes.writing)}
  <MarginNote
    id="codex"
    kind="codex"
    ink={inkOf(card.entry)}
    anchor={{ type: 'pos', pos: card.mention.from }}
    order={card.mention.from}
    anchorEls={marks}
    testid="codex-card"
    role="group"
    aria-label={t('codex.card', { title: card.entry.title })}
    data-entry-id={card.entry.id}
    data-line={card.mention.line}
    data-from={card.mention.from}
    data-source={pointer ? 'pointer' : 'caret'}
    onmouseenter={() => clearTimeout(grace)}
    onmouseleave={() => {
      if (pointer) releasePointer();
    }}
  >
    {#if card.entry.portrait && assets.has(card.entry.portrait)}
      <div class="top">
        <CodexPortrait entry={card.entry} size="sm" decorative />
        <div class="top-text">
          <div class="nh" bind:this={headEl}>{codex.labelFor(entryKey(card.entry))}</div>
          <div class="nm">{card.entry.title}</div>
        </div>
      </div>
    {:else}
      <div class="nh" bind:this={headEl}>{codex.labelFor(entryKey(card.entry))}</div>
      <div class="nm">{card.entry.title}</div>
    {/if}
    {#if card.entry.summary}
      <p>{card.entry.summary}</p>
    {:else}
      <p class="none">{t('codex.noSummary')}</p>
    {/if}
    {#if pointer && appears}
      <p class="appears" data-testid="codex-card-appears">{appears}</p>
    {/if}
    <button class="open" data-testid="codex-card-open" onclick={() => void openEntry(card.entry.id)}>{t('codex.openEntry')}</button>
  </MarginNote>
{/if}

<style>
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 4px;
  }
  .top-text {
    min-width: 0;
  }
  .nh {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--c);
    margin-bottom: 3px;
  }
  .top .nh {
    margin-bottom: 2px;
  }
  .nm {
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
    margin-bottom: 1px;
  }
  p {
    margin: 0;
    text-wrap: pretty;
  }
  .none {
    color: var(--ink-3);
    font-style: italic;
  }
  .appears {
    margin-top: 2px;
    font-size: 13px;
    color: var(--ink-3);
  }
  .open {
    margin: 4px -6px 0;
    padding: 1px 6px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  :global(.note:hover) .open,
  .open:focus-visible {
    opacity: 1;
  }
  .open:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .open:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  @media (prefers-reduced-motion: reduce) {
    .open {
      transition: none;
    }
  }
</style>
