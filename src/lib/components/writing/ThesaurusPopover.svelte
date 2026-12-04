<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { isImeKey } from '../../editor/ime';
  import { highlight, waitForTarget } from '../../help/highlight';
  import { t } from '../../i18n';
  import type { ThesaurusResult } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { packs } from '../../stores/packs.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { matchCase } from '../../writing/text';
  import Icon from '../ui/Icon.svelte';

  const uid = $props.id();
  const W = 380;
  const MAX_H = 440;
  const TITLEBAR_H = 44;
  const MAX_VISIBLE = 3;

  const req = $derived(ui.thesaurusPopover);
  let box = $state<HTMLElement | null>(null);
  let sensesEl = $state<HTMLElement | null>(null);
  let showLoading = $state(false);
  let failed = $state(false);
  let result = $state.raw<ThesaurusResult | null>(null);
  let expanded = $state(false);
  let hasOverflow = $state(false);
  let retrySeq = $state(0);
  let viewportTick = $state(0);
  let anchorOverride = $state.raw<{ left: number; right: number; top: number; bottom: number } | null>(null);
  let lookupSeq = 0;

  const anchor = $derived(anchorOverride ?? req);

  function isTouchLike(): boolean {
    return mobile.isCompact || (typeof window !== 'undefined' && !!window.matchMedia?.('(pointer: coarse)').matches);
  }

  function reanchor(): void {
    viewportTick += 1;
    const view = editorView();
    const r = req;
    if (!view || !r) return;
    const start = view.coordsAtPos(r.from, 1) ?? view.coordsAtPos(r.from, -1);
    const end = view.coordsAtPos(r.to, -1) ?? start;
    if (!start) return;
    anchorOverride = {
      left: start.left,
      right: Math.max(start.right, end?.right ?? start.right),
      top: start.top,
      bottom: Math.max(start.bottom, end?.bottom ?? start.bottom),
    };
  }

  $effect(() => {
    void req;
    anchorOverride = null;
  });

  $effect(() => {
    void mobile.kbPx;
    void mobile.kbOffsetPx;
    void mobile.form;
    void mobile.imeScrollTick;
    if (!req) return;
    const raf = requestAnimationFrame(() => reanchor());
    return () => cancelAnimationFrame(raf);
  });

  const place = $derived.by(() => {
    void viewportTick;
    if (!anchor) return { left: 0, width: W, top: 'auto', bottom: 'auto', maxH: MAX_H };
    const isLand = mobile.isCompact && mobile.form === 'phone-land';
    const leftMargin = isLand ? 80 : 8;
    const rightMargin = isLand && window.innerWidth >= 640 ? 176 : 8;
    const topMargin = mobile.isCompact ? 12 : TITLEBAR_H + 12;
    const botMargin = !mobile.isCompact
      ? 16
      : isLand
        ? mobile.kbOffsetPx + 12
        : (mobile.form === 'tablet' ? 64 : 56) + mobile.kbOffsetPx + 12;
    const width = Math.min(W, Math.max(220, window.innerWidth - leftMargin - rightMargin));
    const left = Math.max(leftMargin, Math.min(anchor.left - 15, window.innerWidth - width - rightMargin));
    const usableBottom = Math.max(topMargin + 80, window.innerHeight - botMargin);
    const availTotal = Math.max(80, usableBottom - topMargin);
    const anchorTop = Math.max(topMargin, Math.min(usableBottom, anchor.top));
    const anchorBottom = Math.max(topMargin, Math.min(usableBottom, anchor.bottom));
    const under = Math.max(0, usableBottom - anchorBottom - 8);
    const over = Math.max(0, anchorTop - topMargin - 8);
    const cap = mobile.isCompact ? availTotal : MAX_H;
    if (isLand && Math.max(under, over) < 160) {
      const rightStart = Math.max(leftMargin, anchor.right + 12);
      const rightRoom = window.innerWidth - rightMargin - rightStart;
      if (rightRoom >= 240) {
        return { left: rightStart, width: Math.min(440, rightRoom), top: `${topMargin}px`, bottom: 'auto', maxH: availTotal };
      }
      const leftRoom = anchor.left - 12 - leftMargin;
      if (leftRoom >= 240) {
        const w = Math.min(440, leftRoom);
        return { left: anchor.left - 12 - w, width: w, top: `${topMargin}px`, bottom: 'auto', maxH: availTotal };
      }
    }
    if (Math.max(under, over) < 120) {
      return { left, width, top: `${topMargin}px`, bottom: 'auto', maxH: availTotal };
    }
    const up = under < cap && over > under;
    return {
      left,
      width,
      top: up ? 'auto' : `${anchorBottom + 8}px`,
      bottom: up ? `${window.innerHeight - anchorTop + 8}px` : 'auto',
      maxH: Math.max(80, Math.min(cap, up ? over : under)),
    };
  });

  const visibleSenses = $derived.by(() => {
    if (!result) return [];
    return expanded ? result.senses : result.senses.slice(0, MAX_VISIBLE);
  });

  const extraCount = $derived(result ? Math.max(0, result.senses.length - MAX_VISIBLE) : 0);

  function syncOverflow(): void {
    const el = sensesEl;
    hasOverflow = !!el && el.scrollHeight > el.clientHeight + 2 && el.scrollTop + el.clientHeight < el.scrollHeight - 2;
  }

  $effect(() => {
    void visibleSenses;
    void place;
    const el = sensesEl;
    if (!el) {
      hasOverflow = false;
      return;
    }
    const ro = new ResizeObserver(syncOverflow);
    ro.observe(el);
    void tick().then(syncOverflow);
    return () => ro.disconnect();
  });

  $effect(() => {
    const r = req;
    void retrySeq;
    if (!r) return;
    let timer: ReturnType<typeof setTimeout> | undefined;
    untrack(() => {
      expanded = false;
      result = null;
      failed = false;
      showLoading = false;
      const seq = ++lookupSeq;
      timer = setTimeout(() => {
        if (seq === lookupSeq && !result && !failed) showLoading = true;
      }, 150);
      void packs
        .lookupThesaurus(r.word)
        .then((res) => {
          if (seq !== lookupSeq) return;
          clearTimeout(timer);
          result = res;
          showLoading = false;
          void tick().then(() => {
            if (!r.focus) return;
            const first = box?.querySelector<HTMLElement>(
              '[data-testid="thesaurus-syn"], [data-testid="thesaurus-open-settings"]',
            );
            (first ?? box)?.focus();
          });
        })
        .catch(() => {
          if (seq !== lookupSeq) return;
          clearTimeout(timer);
          showLoading = false;
          failed = true;
          void tick().then(() => {
            if (!r.focus) return;
            const retryBtn = box?.querySelector<HTMLElement>('[data-testid="thesaurus-retry"]');
            (retryBtn ?? box)?.focus();
          });
        });
    });
    return () => clearTimeout(timer);
  });

  function posLabel(code: string): string {
    if (code === 'n') return t('thesaurus.posNoun');
    if (code === 'v') return t('thesaurus.posVerb');
    if (code === 'a') return t('thesaurus.posAdj');
    if (code === 'r') return t('thesaurus.posAdv');
    return code;
  }

  function close(): void {
    ui.thesaurusPopover = null;
    editorView()?.focus();
  }

  function replaceWith(word: string): void {
    const view = editorView();
    const r = req;
    if (view && r) {
      const current = view.state.sliceDoc(r.from, r.to);
      if (current === r.word) {
        const next = matchCase(current, word);
        view.dispatch({
          changes: { from: r.from, to: r.to, insert: next },
          selection: { anchor: r.from + next.length },
          userEvent: 'input.replace',
        });
      }
    }
    close();
  }

  async function openPackSettings(): Promise<void> {
    ui.thesaurusPopover = null;
    ui.openSettings?.('general');
    const row = await waitForTarget('[data-testid="pack-row-en-thesaurus"]');
    if (!row) return;
    highlight(row, { focus: false });
    const btn = row.querySelector<HTMLElement>(
      '[data-testid^="pack-download-"]:not(:disabled), [data-testid^="pack-cancel-"]:not(:disabled)',
    );
    btn?.focus({ preventScroll: true });
  }

  function onkeydown(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key === 'Tab' && box) {
      const list = [...box.querySelectorAll<HTMLElement>('button:not(:disabled)')];
      if (!list.length) return;
      const active = document.activeElement as HTMLElement | null;
      const i = active ? list.indexOf(active) : -1;
      e.preventDefault();
      if (i < 0) {
        (e.shiftKey ? list[list.length - 1] : list[0])?.focus();
      } else {
        list[(i + (e.shiftKey ? -1 : 1) + list.length) % list.length]?.focus();
      }
    }
  }

  function onWindowKeydown(e: KeyboardEvent): void {
    if (isImeKey(e) || e.key !== 'Escape') return;
    e.preventDefault();
    e.stopPropagation();
    close();
  }

  function onfocusout(e: FocusEvent): void {
    const to = e.relatedTarget as Node | null;
    if (to && box && !box.contains(to)) ui.thesaurusPopover = null;
  }

  function onpointerdown(e: PointerEvent): void {
    if (box && !box.contains(e.target as Node)) ui.thesaurusPopover = null;
  }

  function onresize(): void {
    reanchor();
  }
</script>

<svelte:window
  onpointerdown={req ? onpointerdown : undefined}
  onresize={req ? onresize : undefined}
  onkeydown={req ? onWindowKeydown : undefined}
/>

{#if req}
  <div
    class="pop"
    class:short={place.maxH < 180}
    role="dialog"
    data-chrome="popover"
    aria-modal="false"
    aria-labelledby="{uid}-word"
    tabindex="-1"
    data-testid="thesaurus-popover"
    style:left="{place.left}px"
    style:top={place.top}
    style:bottom={place.bottom}
    style:width="{place.width}px"
    style:max-height="{place.maxH}px"
    bind:this={box}
    onpointerdown={(e) => {
      if (isTouchLike() && (e.target as Element | null)?.closest('button')) e.preventDefault();
    }}
    {onkeydown}
    {onfocusout}
  >
    <div class="head">
      <div class="word-row">
        <span class="word" id="{uid}-word" data-testid="thesaurus-word">{req.word}</span>
        {#if result?.lemma && result.lemma.toLowerCase() !== req.word.toLowerCase()}
          <span class="lemma" data-testid="thesaurus-lemma">{result.lemma}</span>
        {/if}
      </div>
      <button type="button" class="close" aria-label={t('thesaurus.close')} onclick={close}>
        <Icon name="close" size={12} />
      </button>
    </div>

    {#if showLoading}
      <p class="note">{t('thesaurus.loading')}</p>
    {:else if failed}
      <p class="note" role="status" data-testid="thesaurus-failed">{t('thesaurus.failed')}</p>
      <button type="button" class="retry-btn" data-testid="thesaurus-retry" onclick={() => (retrySeq += 1)}>
        {t('packs.tryAgain')}
      </button>
    {:else if result && !result.installed}
      <p class="note" data-testid="thesaurus-not-installed">{t('thesaurus.notInstalled')}</p>
      <div class="sheet-actions">
        <button type="button" class="btn-action" data-testid="thesaurus-open-settings" onclick={() => void openPackSettings()}>
          {t('thesaurus.openPacks')}
        </button>
      </div>
    {:else if result && result.senses.length === 0}
      <p class="note" data-testid="thesaurus-empty">{t('thesaurus.empty', { word: req.word })}</p>
    {:else if result}
      <p class="replace-hint">{t('thesaurus.replaceHint', { word: req.word })}</p>
      <div class="senses" class:fade={hasOverflow} data-testid="thesaurus-senses" bind:this={sensesEl} onscroll={syncOverflow}>
        {#each visibleSenses as sense, idx (idx)}
          <div class="sense" data-testid="thesaurus-sense">
            <div class="sense-head">
              <span class="pos">{posLabel(sense.pos)}</span>
              <span class="gloss">{sense.gloss}</span>
            </div>
            {#if sense.synonyms.length}
              <div class="chips" role="group" aria-label={t('thesaurus.synonyms')}>
                {#each sense.synonyms as syn (syn)}
                  <button
                    type="button"
                    class="chip"
                    data-testid="thesaurus-syn"
                    aria-label={t('thesaurus.replaceWith', { word: syn })}
                    onclick={() => replaceWith(syn)}
                  >{syn}</button>
                {/each}
              </div>
            {/if}
            {#if sense.related.length}
              <div class="subrow">
                <span class="sublabel">{t('thesaurus.related')}</span>
                <div class="chips">
                  {#each sense.related.slice(0, 8) as rel (rel)}
                    <button
                      type="button"
                      class="chip muted"
                      data-testid="thesaurus-rel"
                      aria-label={t('thesaurus.replaceWith', { word: rel })}
                      onclick={() => replaceWith(rel)}
                    >{rel}</button>
                  {/each}
                </div>
              </div>
            {/if}
            {#if sense.antonyms.length}
              <div class="subrow">
                <span class="sublabel">{t('thesaurus.antonyms')}</span>
                <div class="chips">
                  {#each sense.antonyms as ant (ant)}
                    <button
                      type="button"
                      class="chip muted"
                      data-testid="thesaurus-ant"
                      aria-label={t('thesaurus.replaceWith', { word: ant })}
                      onclick={() => replaceWith(ant)}
                    >{ant}</button>
                  {/each}
                </div>
              </div>
            {/if}
          </div>
        {/each}
      </div>
      {#if extraCount > 0}
        <button type="button" class="more" data-testid="thesaurus-more" onclick={() => (expanded = !expanded)}>
          {expanded ? t('thesaurus.showLess') : t('thesaurus.showMore', { n: extraCount })}
        </button>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .pop {
    position: fixed;
    z-index: 46;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 12px 14px;
    box-shadow: 0 18px 36px -20px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 10px;
    animation: pop-in 0.14s var(--ease);
  }
  @keyframes pop-in {
    from {
      opacity: 0;
      transform: translateY(-2px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pop {
      animation: none;
    }
  }
  .pop:focus {
    outline: none;
  }
  .pop :global(.btn-action:focus-visible) {
    outline: none;
    border-color: var(--akari);
    box-shadow: 0 0 0 var(--focus-ring-width, 1px) var(--focus-ring);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border-bottom: 1px solid var(--line);
    padding-bottom: 8px;
    flex: none;
  }
  .word-row {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .word {
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink);
  }
  .lemma {
    font-size: var(--ui-small);
    color: var(--ink-3);
  }
  .close {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-right: -6px;
    color: var(--ink-3);
    border-radius: 4px;
    flex: none;
  }
  @media (hover: hover) {
    .close:hover {
      color: var(--ink);
      background: var(--bg-hover);
    }
  }
  .replace-hint {
    margin: -4px 0 0;
    font-size: var(--ui-small);
    color: var(--ink-3);
    flex: none;
  }
  .note {
    margin: 0;
    font-size: 13px;
    color: var(--ink-2);
    line-height: 1.5;
  }
  .senses {
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 2px 0 4px;
    scrollbar-width: thin;
    scrollbar-color: var(--ink-3) transparent;
  }
  .senses.fade {
    padding-bottom: 24px;
    margin-bottom: -6px;
    mask-image: linear-gradient(to bottom, var(--ink) calc(100% - 28px), transparent);
  }
  .sense {
    display: grid;
    grid-template-columns: 72px 1fr;
    column-gap: 10px;
    row-gap: 8px;
    align-items: baseline;
  }
  .sense + .sense {
    border-top: 1px solid var(--line);
    padding-top: 12px;
  }
  .sense-head,
  .subrow {
    display: contents;
  }
  .sense > .chips {
    grid-column: 2;
  }
  .pop.short {
    overflow-y: auto;
  }
  .pop.short .senses {
    overflow-y: visible;
  }
  .pop.short .senses.fade {
    padding-bottom: 4px;
    margin-bottom: 0;
    mask-image: none;
  }
  .pos,
  .sublabel {
    font-size: var(--ui-small);
    letter-spacing: 0;
    text-transform: none;
    color: var(--ink-3);
  }
  .pos {
    font-style: italic;
  }
  .gloss {
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    min-height: 28px;
    padding: 3px 9px;
    border: 1px solid color-mix(in oklch, var(--ink-3) 25%, var(--line));
    border-radius: 4px;
    font-size: 13px;
    color: var(--ink);
    background: transparent;
    transition: background-color 0.12s, border-color 0.12s;
  }
  @media (hover: hover) {
    .chip:hover {
      background: var(--bg-hover);
      border-color: var(--akari);
    }
  }
  .chip:focus-visible {
    outline: none;
    background: var(--bg-hover);
    border-color: var(--akari);
    box-shadow: 0 0 0 var(--focus-ring-width, 1px) var(--focus-ring);
  }
  .chip.muted {
    color: var(--ink-2);
    border-color: var(--line);
  }
  .more {
    align-self: flex-start;
    padding: 3px 6px;
    margin: -3px 0 -3px -6px;
    border-radius: 4px;
    font-size: var(--ui-small);
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 3px;
    flex: none;
  }
  .more:focus-visible {
    outline: none;
    color: var(--ink);
    box-shadow: 0 0 0 var(--focus-ring-width, 1px) var(--focus-ring);
  }
  @media (hover: hover) {
    .more:hover {
      color: var(--ink);
    }
  }
  @media (max-width: 480px) {
    .sense {
      grid-template-columns: 1fr;
      row-gap: 6px;
    }
    .sense-head {
      display: flex;
      flex-direction: column;
      gap: 2px;
    }
    .subrow {
      display: flex;
      flex-direction: column;
      gap: 4px;
    }
    .sense > .chips {
      grid-column: auto;
    }
  }
  .retry-btn {
    align-self: flex-start;
    min-height: 28px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-size: var(--ui-small);
    color: var(--ink-2);
    transition: color 0.12s, border-color 0.12s;
  }
  @media (hover: hover) {
    .retry-btn:hover {
      color: var(--ink);
      border-color: var(--ink-3);
    }
  }
  .retry-btn:focus-visible {
    outline: none;
    color: var(--ink);
    border-color: var(--akari);
    box-shadow: 0 0 0 var(--focus-ring-width, 1px) var(--focus-ring);
  }
  @media (pointer: coarse) {
    .chip,
    .more,
    .retry-btn,
    .pop :global(.btn-action) {
      min-height: 44px;
      min-width: 44px;
    }
    .close {
      min-height: 44px;
      min-width: 44px;
      margin: -8px -16px -8px 0;
    }
  }
</style>
