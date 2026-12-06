<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { isImeKey } from '../../editor/ime';
  import { highlight, waitForTarget } from '../../help/highlight';
  import { t } from '../../i18n';
  import type { ThesaurusResult } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { packs } from '../../stores/packs.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { looksIndonesian, matchCase } from '../../writing/text';
  import Icon from '../ui/Icon.svelte';

  const uid = $props.id();
  const W = 448;
  const MAX_H = 560;
  const TITLEBAR_H = 44;
  const MAX_VISIBLE = 3;

  const req = $derived(ui.thesaurusPopover);
  let box = $state<HTMLElement | null>(null);
  let showLoading = $state(false);
  let failed = $state(false);
  let result = $state.raw<ThesaurusResult | null>(null);
  let expanded = $state(false);
  let retrySeq = $state(0);
  let viewportTick = $state(0);
  let anchorOverride = $state.raw<{ left: number; right: number; top: number; bottom: number } | null>(null);
  let lookupSeq = 0;
  let sensesEl = $state<HTMLElement | null>(null);
  let fadeBottom = $state(false);

  function updateFade(): void {
    const el = sensesEl;
    fadeBottom = !!el && el.scrollHeight - el.scrollTop - el.clientHeight > 2;
  }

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
      const lineGap = 6;
      const belowTop = anchorBottom + lineGap;
      const belowRoom = usableBottom - belowTop;
      const aboveRoom = anchorTop - lineGap - topMargin;
      const vertical =
        Math.max(belowRoom, aboveRoom) < 120
          ? { top: `${topMargin}px`, bottom: 'auto', maxH: availTotal }
          : belowRoom >= aboveRoom
            ? { top: `${belowTop}px`, bottom: 'auto', maxH: belowRoom }
            : { top: 'auto', bottom: `${window.innerHeight - anchorTop + lineGap}px`, maxH: aboveRoom };
      const rightStart = Math.max(leftMargin, anchor.right + 12);
      const rightRoom = window.innerWidth - rightMargin - rightStart;
      if (rightRoom >= 240) {
        return { left: rightStart, width: Math.min(W, rightRoom), ...vertical };
      }
      const leftRoom = anchor.left - 12 - leftMargin;
      if (leftRoom >= 240) {
        const w = Math.min(W, leftRoom);
        return { left: anchor.left - 12 - w, width: w, ...vertical };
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

  $effect(() => {
    const el = sensesEl;
    void visibleSenses;
    void place.maxH;
    if (!el) {
      fadeBottom = false;
      return;
    }
    const raf = requestAnimationFrame(updateFade);
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(updateFade) : null;
    ro?.observe(el);
    return () => {
      cancelAnimationFrame(raf);
      ro?.disconnect();
    };
  });

  const visibleSenses = $derived.by(() => {
    if (!result) return [];
    return expanded ? result.senses : result.senses.slice(0, MAX_VISIBLE);
  });

  const extraCount = $derived(result ? Math.max(0, result.senses.length - MAX_VISIBLE) : 0);

  function detectLookupLang(from: number): 'en' | 'id' {
    const view = editorView();
    if (view && from >= 0 && from <= view.state.doc.length) {
      const line = view.state.doc.lineAt(from).text;
      if (looksIndonesian(line)) return 'id';
      const words = line.toLowerCase().match(/[a-z']+/g);
      if (words && words.length >= 4) return 'en';
    }
    return settings.resolvedLocale === 'id' ? 'id' : 'en';
  }

  let lookupLang = $state<'en' | 'id'>('en');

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
      const lang = detectLookupLang(r.from);
      lookupLang = lang;
      const seq = ++lookupSeq;
      timer = setTimeout(() => {
        if (seq === lookupSeq && !result && !failed) showLoading = true;
      }, 150);
      void packs
        .lookupThesaurus(r.word, lang)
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

  function registerLabel(reg: string | null | undefined): string {
    if (reg === 'baku') return t('thesaurus.regBaku');
    if (reg === 'sastra') return t('thesaurus.regSastra');
    if (reg === 'percakapan') return t('thesaurus.regPercakapan');
    return '';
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
    const targetPack = lookupLang === 'id' ? 'id-thesaurus' : 'en-thesaurus';
    ui.thesaurusPopover = null;
    ui.openSettings?.('general');
    const row = await waitForTarget(`[data-testid="pack-row-${targetPack}"]`);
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
      <div
        class="senses"
        class:fade-bottom={fadeBottom}
        data-testid="thesaurus-senses"
        bind:this={sensesEl}
        onscroll={updateFade}
      >
        {#each visibleSenses as sense, idx (idx)}
          {@const regText = registerLabel(sense.register)}
          <div class="sense" data-testid="thesaurus-sense">
            <div class="sense-head">
              <div class="rail">
                <span class="pos">{posLabel(sense.pos)}</span>
                {#if regText}
                  <span class="reg" data-register={sense.register} data-testid="thesaurus-register">{regText}</span>
                {/if}
              </div>
              <div class="sense-meta">
                {#if sense.gloss}
                  <span class="gloss">{sense.gloss}</span>
                {/if}
                {#if sense.nuance}
                  <p class="nuance" data-testid="thesaurus-nuance">{sense.nuance}</p>
                {/if}
              </div>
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
    border-radius: 3px;
    padding: 12px 14px;
    box-shadow: 0 10px 24px -16px var(--shadow);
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
    padding: 2px 0 12px;
    scroll-snap-type: y proximity;
    scrollbar-width: thin;
    scrollbar-gutter: stable;
    scrollbar-color: var(--ink-3) transparent;
  }
  .sense {
    display: grid;
    grid-template-columns: 64px 1fr;
    column-gap: 10px;
    row-gap: 7px;
    align-items: start;
    scroll-snap-align: end;
  }
  .sense + .sense {
    border-top: 1px solid var(--line);
    padding-top: 11px;
  }
  .sense-head,
  .subrow {
    display: contents;
  }
  .sense > .chips {
    grid-column: 2;
  }
  .senses.fade-bottom {
    -webkit-mask-image: linear-gradient(to bottom, var(--ink) calc(100% - 20px), transparent);
    mask-image: linear-gradient(to bottom, var(--ink) calc(100% - 20px), transparent);
  }
  .pop.short {
    overflow-y: auto;
    padding: 8px 12px 10px;
    gap: 6px;
  }
  .pop.short .head {
    padding-bottom: 6px;
  }
  .pop.short .replace-hint {
    margin-top: -2px;
  }
  .pop.short .senses {
    flex: 1 1 auto;
    min-height: 56px;
    padding-bottom: 8px;
  }
  .rail {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding-top: 2px;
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
  .reg {
    font-family: var(--serif);
    font-style: normal;
    font-size: 11px;
    line-height: 1.35;
    letter-spacing: 0;
    color: var(--ink-3);
  }
  .sense-meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .gloss {
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink);
    text-wrap: pretty;
  }
  .nuance {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--ink-2);
    font-style: italic;
    text-wrap: pretty;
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
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    background: var(--bg-hover);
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
    .rail {
      flex-direction: row;
      align-items: baseline;
      gap: 8px;
      padding-top: 0;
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
