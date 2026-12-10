<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { packs } from '../../stores/packs.svelte';
  import { ui } from '../../stores/ui.svelte';
  import type { GrammarLint } from '../../writing/text';
  import { formatGrammarMessage } from './grammarMessage';
  import { computePopoverPlacement } from './popoverPlace';

  const uid = $props.id();
  const W = 352;
  const MAX_H = 260;
  const TITLEBAR_H = 44;

  const req = $derived(ui.grammarPopover);
  let box = $state<HTMLElement | null>(null);
  let viewportTick = $state(0);
  let anchorOverride = $state.raw<{ left: number; right: number; top: number; bottom: number } | null>(null);

  const anchor = $derived(anchorOverride ?? req);

  function isTouchLike(): boolean {
    return mobile.isCompact || (typeof window !== 'undefined' && !!window.matchMedia?.('(pointer: coarse)').matches);
  }

  function reanchor(): void {
    viewportTick += 1;
    const view = editorView();
    const r = req;
    if (!view || !r) return;
    const start = view.coordsAtPos(r.lint.from, 1) ?? view.coordsAtPos(r.lint.from, -1);
    const end = view.coordsAtPos(r.lint.to, -1) ?? start;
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
    return computePopoverPlacement({
      anchor,
      viewportW: window.innerWidth,
      viewportH: window.innerHeight,
      maxW: W,
      maxH: MAX_H,
      titlebarH: TITLEBAR_H,
      isCompact: mobile.isCompact,
      form: mobile.form,
      kbOffsetPx: mobile.kbOffsetPx,
      fullWidthOnCompactPortrait: true,
      compactMaxH: 'capped',
      landSideVertical: 'full',
    });
  });

  $effect(() => {
    const r = req;
    if (!r || !r.focus) return;
    untrack(() => {
      void tick().then(() => {
        const first =
          box?.querySelector<HTMLElement>('[data-testid="grammar-fix"]') ??
          box?.querySelector<HTMLElement>('.act');
        (first ?? box)?.focus();
      });
    });
  });

  function kindLabel(kind: string): string {
    if (kind === 'spelling') return t('grammar.kindSpelling');
    if (kind === 'style') return t('grammar.kindStyle');
    return t('grammar.kindGrammar');
  }

  function localizedMessage(lint: GrammarLint): string {
    const view = editorView();
    const word = view && lint.from >= 0 && lint.to <= view.state.doc.length
      ? view.state.sliceDoc(lint.from, lint.to).trim()
      : '';
    return formatGrammarMessage(lint, word);
  }

  function close(): void {
    ui.grammarPopover = null;
    editorView()?.focus();
  }

  function applySuggestion(replacement: string): void {
    const view = editorView();
    const r = req;
    if (view && r) {
      view.dispatch({
        changes: { from: r.lint.from, to: r.lint.to, insert: replacement },
        selection: { anchor: r.lint.from + replacement.length },
        userEvent: 'input.replace',
      });
    }
    close();
  }

  function addToDictionary(): void {
    const view = editorView();
    const r = req;
    if (!view || !r) return;
    const word = view.state.sliceDoc(r.lint.from, r.lint.to).trim();
    if (word) void packs.addWord(word);
    close();
  }

  async function ignoreRule(): Promise<void> {
    const r = req;
    if (!r) return;
    const rule = r.lint.rule;
    close();
    if (await packs.ignoreRule(rule)) {
      ui.toast(t('grammar.ignoredToast'), 'info', {
        key: 'grammar-ignore',
        action: { label: t('grammar.undoIgnore'), run: () => void packs.restoreRule(rule) },
      });
    }
  }

  function pauseScene(): void {
    const id = editorSession.activeId;
    if (id) {
      packs.togglePauseScene(id);
      ui.toast(t('grammar.pausedToast'), 'info', {
        key: 'grammar-pause',
        action: { label: t('grammar.resumeShort'), run: () => packs.togglePauseScene(id) },
      });
    }
    close();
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
    if (to && box && !box.contains(to)) ui.grammarPopover = null;
  }

  function onpointerdown(e: PointerEvent): void {
    if (box && !box.contains(e.target as Node)) ui.grammarPopover = null;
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
    role="dialog"
    data-chrome="popover"
    aria-modal="false"
    aria-labelledby="{uid}-msg"
    tabindex="-1"
    data-testid="grammar-popover"
    data-kind={req.lint.kind}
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
      <span class="kind k-{req.lint.kind}">{kindLabel(req.lint.kind)}</span>
    </div>

    <p class="msg" id="{uid}-msg" data-testid="grammar-message">{localizedMessage(req.lint)}</p>

    {#if req.lint.suggestions.length}
      <div class="chips" role="group" aria-label={t('grammar.suggestions')}>
        {#each req.lint.suggestions as sug (sug)}
          <button type="button" class="chip" data-testid="grammar-fix" onclick={() => applySuggestion(sug)}>
            {sug === '' ? t('grammar.removeWord') : sug}
          </button>
        {/each}
      </div>
    {/if}

    <div class="actions">
      {#if req.lint.kind === 'spelling' && req.lint.rule !== 'IdDiPrefix'}
        <button type="button" class="act" data-testid="grammar-add-word" onclick={addToDictionary}>
          {t('grammar.addWord')}
        </button>
      {/if}
      {#if req.lint.kind !== 'spelling' || req.lint.rule === 'IdKataBaku' || req.lint.rule === 'IdDiPrefix'}
        <button type="button" class="act" data-testid="grammar-ignore-rule" onclick={ignoreRule}>
          {t('grammar.ignoreRule')}
        </button>
      {/if}
      <button type="button" class="act" data-testid="grammar-pause-scene" onclick={pauseScene}>
        {t('grammar.pauseScene')}
      </button>
    </div>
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
    overflow-y: auto;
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
  .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .kind {
    font-size: var(--ui-small);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  .k-spelling {
    color: var(--shu);
  }
  .k-grammar {
    color: var(--ai);
  }
  .k-style {
    color: var(--kuchiba);
  }
  :global(:root[data-theme='light']) .k-spelling {
    color: color-mix(in oklch, var(--shu) 86%, var(--ink));
  }
  :global(:root[data-theme='light']) .k-grammar {
    color: color-mix(in oklch, var(--ai) 86%, var(--ink));
  }
  :global(:root[data-theme='light']) .k-style {
    color: color-mix(in oklch, var(--kuchiba) 86%, var(--ink));
  }
  .msg {
    margin: 0;
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink);
    text-wrap: pretty;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chip {
    min-width: 36px;
    min-height: 28px;
    padding: 3px 12px;
    border: 1px solid color-mix(in oklch, var(--ink-3) 28%, var(--line));
    border-radius: var(--radius-sm);
    font-family: var(--serif);
    font-size: 15px;
    text-align: center;
    color: var(--ink);
    background: color-mix(in oklch, var(--ink) 4%, transparent);
    transition: background-color 0.12s, border-color 0.12s;
  }
  @media (hover: hover) {
    .chip:hover {
      background: var(--bg-hover);
      border-color: var(--ink-3);
    }
  }
  .chip:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    background: var(--bg-hover);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
    border-top: 1px solid var(--line);
    padding-top: 8px;
  }
  .act {
    min-height: 28px;
    padding: 2px 6px;
    margin: -2px -6px;
    border-radius: var(--radius-sm);
    font-size: var(--ui-small);
    color: var(--ink-2);
    transition: background-color 0.12s, color 0.12s;
  }
  @media (hover: hover) {
    .act:hover {
      background: var(--bg-hover);
      color: var(--ink);
    }
  }
  .act:focus-visible {
    background: var(--bg-hover);
    color: var(--ink);
  }
  @media (pointer: coarse) {
    .chip,
    .act {
      min-height: 44px;
      min-width: 44px;
    }
  }
</style>
