<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { EditorSelection } from '@codemirror/state';
  import type { EditorView, ViewUpdate } from '@codemirror/view';
  import { editorView } from '../../editor/codemirror';
  import { activeFormats, type ActiveFormats } from '../../editor/format';
  import { bubbleGroups, bubbleKey, isBubbleEntryKey, itemEnabled, itemLabel, shown as keyText, type FormatItem } from '../../editor/formatItems';
  import Glyph from './Glyph.svelte';
  import { isComposing, isImeKey } from '../../editor/ime';
  import { onViewUpdate } from '../../editor/viewUpdates';
  import { isMobileOs } from '../../platform';
  import { t } from '../../i18n';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { BUBBLE_H, BUBBLE_H_TOUCH, EDGE, bubbleWidth, placeBubble, placeHint, type Placement } from './place';

  const SETTLE_MS = 140;
  const AFTER_FORMAT_MS = 40;
  const uid = $props.id();

  let el = $state<HTMLDivElement>();
  let shown = $state(false);
  let place = $state<Placement>({ left: 0, top: 0, below: false });
  let flags = $state.raw<ActiveFormats | null>(null);
  let blockedNote = $state.raw<Map<string, string>>(new Map());
  let hint = $state(false);
  let hintAt = $state<{ below: boolean; top: number | null }>({ below: false, top: null });
  let groups = $state.raw<FormatItem[][]>([]);
  const isTouch = isMobileOs();
  const bubbleH = isTouch ? BUBBLE_H_TOUCH : BUBBLE_H;
  const width = $derived(bubbleWidth(groups.flat().length, groups.length - 1, isTouch));
  const flat = $derived(groups.flat());
  let at = $state(0);

  let pointerDown = false;
  let suppressed = false;
  let readFrame: number | null = null;
  let retryFrame: number | null = null;
  let measureGen = 0;
  let parked = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const MEASURE = {};

  function clearRetry(): void {
    if (retryFrame !== null) {
      cancelAnimationFrame(retryFrame);
      retryFrame = null;
    }
  }

  function scheduleRetry(gen: number): void {
    if (retryFrame !== null) return;
    retryFrame = requestAnimationFrame(() => {
      retryFrame = null;
      if (gen === measureGen) measure();
    });
  }

  function focusOk(view: EditorView): boolean {
    if (view.hasFocus) return true;
    const active = document.activeElement;
    return !!active && !!el?.contains(active);
  }

  function eligible(view: EditorView): boolean {
    const { state } = view;
    return !suppressed && ui.view === 'write' && !!editorSession.activeId && !state.readOnly && !isComposing(view) && !state.selection.main.empty && !ui.linkPopover && focusOk(view);
  }

  function canMeasure(gen: number, view: EditorView): boolean {
    return gen === measureGen && !pointerDown && eligible(view);
  }

  function hide(): void {
    measureGen++;
    clearTimeout(timer);
    clearRetry();
    parked = false;
    if (!shown) return;
    const hadFocus = !!el && el.contains(document.activeElement);
    shown = false;
    hint = false;
    at = 0;
    if (hadFocus) editorView()?.focus();
  }

  function focusAt(i: number): void {
    at = Math.max(0, Math.min(i, flat.length - 1));
    el?.querySelectorAll<HTMLButtonElement>('button')[at]?.focus();
  }

  function onkey(e: KeyboardEvent): void {
    const r = bubbleKey(e, flat, at);
    if (!r) return;
    e.preventDefault();
    e.stopPropagation();
    if (r.kind === 'move') focusAt(r.to);
    else if (r.kind === 'leave') editorView()?.focus();
    else if (!blockedNote.has(r.item.id)) {
      const view = editorView();
      if (!view) return;
      at = flat.indexOf(r.item);
      if (r.item.opens) {
        view.focus();
        run(r.item);
      } else {
        document.getSelection()?.removeAllRanges();
        run(r.item);
        view.focus();
      }
    }
  }

  function schedule(delay: number): void {
    clearTimeout(timer);
    timer = setTimeout(measure, delay);
  }

  function measure(): void {
    const gen = ++measureGen;
    clearRetry();
    const view = editorView();
    if (!view || pointerDown || !eligible(view)) return hide();
    const next = bubbleGroups();
    const w = bubbleWidth(next.flat().length, next.length - 1, isTouch);
    view.requestMeasure({
      key: MEASURE,
      read(v) {
        if (!canMeasure(gen, v)) return null;
        const frame = Number(document.timeline.currentTime ?? -1);
        if (frame >= 0 && frame === readFrame) return 'again' as const;
        readFrame = frame;
        const sel = v.state.selection.main;
        const a = v.coordsAtPos(sel.from, 1) ?? v.coordsAtPos(sel.from, -1);
        const b = v.coordsAtPos(sel.to, -1) ?? v.coordsAtPos(sel.to, 1);
        if (!a || !b) return null;
        let right = b.right;
        if (b.top - a.top > 2) {
          const end = v.moveToLineBoundary(EditorSelection.cursor(sel.from, 1), true, true).head;
          right = (v.coordsAtPos(end, -1) ?? a).right;
        }
        const desk = v.dom.closest('[data-testid="write-view"]')?.getBoundingClientRect();
        const minTop = desk?.top ?? 0;
        const p = placeBubble({
          first: { left: a.left, right: Math.max(right, a.left), top: a.top, bottom: a.bottom },
          pitch: v.defaultLineHeight,
          lastBottom: b.bottom,
          width: w,
          height: bubbleH,
          viewport: { width: window.innerWidth, height: window.innerHeight },
          minTop,
          minLeft: desk ? Math.round(desk.left + EDGE) : undefined,
          maxRight: desk ? Math.round(desk.right - EDGE) : undefined,
          preferBelow: isTouch,
        });
        if (!p) return 'parked' as const;
        return { ...p, hint: placeHint(p, { lastBottom: b.bottom, height: bubbleH, viewport: { height: window.innerHeight } }) };
      },
      write(p, v) {
        if (gen !== measureGen) return;
        if (!p) return hide();
        if (p === 'again') return scheduleRetry(gen);
        if (p === 'parked') {
          shown = false;
          hint = false;
          parked = true;
          return;
        }
        parked = false;
        place = p;
        hintAt = p.hint;
        flags = activeFormats(v.state);
        const notes = new Map<string, string>();
        for (const item of next.flat()) {
          const can = itemEnabled(item, v.state);
          if (!can.ok) notes.set(item.id, can.note ?? '');
        }
        blockedNote = notes;
        groups = next;
        if (!shown) {
          shown = true;
          if (!isTouch && !settings.hintsSeen.includes('bubble')) {
            hint = true;
            settings.markHintSeen('bubble');
          }
        }
      },
    });
  }

  function hideOnBlur(): void {
    queueMicrotask(() => {
      const view = editorView();
      if (!view || !focusOk(view)) hide();
    });
  }

  function needsBubbleReschedule(u: ViewUpdate): boolean {
    return u.selectionSet || u.docChanged || u.focusChanged || u.geometryChanged;
  }

  function shouldSkipHiddenUpdate(u: ViewUpdate): boolean {
    return !shown && (!u.selectionSet || u.state.selection.main.empty) && !u.focusChanged;
  }

  function bubbleDelay(formatting: boolean, focusChanged: boolean): number {
    if (formatting) return AFTER_FORMAT_MS;
    return shown || focusChanged ? 0 : SETTLE_MS;
  }

  function onUpdate(u: ViewUpdate): void {
    if (u.transactions.some((tr) => tr.isUserEvent('select.search'))) {
      suppressed = true;
      return hide();
    }
    if (suppressed) {
      if (u.selectionSet || u.docChanged) suppressed = false;
      else return;
    }
    if (shouldSkipHiddenUpdate(u)) return;
    if (isComposing(u.view)) return hide();
    const formatting = u.transactions.some((tr) => tr.isUserEvent('input.format'));
    if (u.docChanged && !formatting) return hide();
    if (u.focusChanged && !u.view.hasFocus) return hideOnBlur();
    if (u.state.selection.main.empty) return hide();
    if (needsBubbleReschedule(u) && !pointerDown) schedule(bubbleDelay(formatting, u.focusChanged));
  }

  function run(item: FormatItem): void {
    const view = editorView();
    if (!view || blockedNote.has(item.id)) return;
    item.run(view);
    schedule(AFTER_FORMAT_MS);
  }

  onMount(() => {
    const off = onViewUpdate(onUpdate);
    const down = (e: PointerEvent) => {
      const view = editorView();
      if (view && e.button === 0 && view.dom.contains(e.target as Node)) {
        suppressed = false;
        pointerDown = true;
        hide();
      }
    };
    const up = () => {
      if (!pointerDown) return;
      pointerDown = false;
      schedule(0);
    };
    const key = (e: KeyboardEvent) => {
      const view = editorView();
      if (!shown || isImeKey(e) || !view?.hasFocus || isComposing(view)) return;
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        hide();
      } else if (isBubbleEntryKey(e)) {
        e.preventDefault();
        e.stopPropagation();
        focusAt(at);
      }
    };
    const follow = () => {
      if (shown || parked) measure();
    };
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('pointerup', up, true);
    window.addEventListener('keydown', key, true);
    window.addEventListener('scroll', follow, { capture: true, passive: true });
    window.addEventListener('resize', follow);
    return () => {
      measureGen++;
      off();
      clearTimeout(timer);
      clearRetry();
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('pointerup', up, true);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('scroll', follow, true);
      window.removeEventListener('resize', follow);
    };
  });

  $effect(() => {
    void ui.view;
    void editorSession.activeId;
    void ui.settingsOpen;
    void ui.compileOpen;
    void ui.editorMenu;
    untrack(hide);
  });

  $effect(() => {
    if (ui.linkPopover) untrack(hide);
    else {
      untrack(() => {
        const view = editorView();
        if (view && !pointerDown && eligible(view)) schedule(0);
      });
    }
  });

  const pressed = (item: FormatItem) => (item.active ? !!flags && item.active(flags) : undefined);
</script>

{#if shown}
<div
  class="bubble"
  class:below={place.below}
  class:hint-below={hintAt.below}
  role="toolbar" data-chrome="popover"
  aria-label={t('format.bubble')}
  aria-orientation="horizontal"
  aria-describedby={hint ? `${uid}-keys ${uid}-hint` : `${uid}-keys`}
  data-testid="format-bubble"
  bind:this={el}
  style:left="{place.left}px"
  style:top="{place.top}px"
  style:width="{width}px"
>
  {#each groups as group, g (g)}
    {#if g > 0}<span class="sep" aria-hidden="true"></span>{/if}
    {#each group as item (item.id)}
      {@const i = flat.indexOf(item)}
      <button
        type="button"
        tabindex={i === at ? 0 : -1}
        data-testid="format-{item.id}"
        data-group={item.group}
        aria-label={itemLabel(item)}
        aria-pressed={pressed(item)}
        aria-keyshortcuts={[item.aria, item.letter?.toUpperCase()].filter(Boolean).join(' ') || undefined}
        aria-disabled={blockedNote.has(item.id) || undefined}
        title={blockedNote.get(item.id) ?? (item.keys ? `${itemLabel(item)} · ${keyText(item.keys)}` : itemLabel(item))}
        onmousedown={(e) => e.preventDefault()}
        onfocus={() => (at = i)}
        onkeydown={onkey}
        onclick={() => run(item)}
      >
        {#if item.icon}<Icon name={item.icon} size={15} />{:else if item.glyph}<Glyph name={item.glyph} size={15} />{:else}{itemLabel(item)}{/if}
        {#if item.letter}<span class="acc" aria-hidden="true">{item.letter.toUpperCase()}</span>{/if}
      </button>
    {/each}
  {/each}
  <span class="visually-hidden" id="{uid}-keys">{t('format.bubbleKeys')}</span>
  {#if hint}
    <p class="hint" id="{uid}-hint" data-testid="format-hint" style:top={hintAt.below && hintAt.top !== null ? `${hintAt.top - place.top - 1}px` : undefined}>
      {t(isMobileOs() ? 'mobile.formatHint' : 'format.hint')}
    </p>
  {/if}
</div>
{/if}

<style>
  .bubble {
    position: fixed;
    z-index: 30;
    display: flex;
    align-items: center;
    gap: 1px;
    height: 28px;
    padding: 0 3px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow:
      0 0 0 2px var(--bg),
      0 12px 26px -16px var(--shadow);
    animation: bubble-in 0.14s var(--ease);
  }
  .bubble.below {
    animation-name: bubble-in-below;
  }
  @keyframes bubble-in {
    from {
      opacity: 0;
      transform: translateY(3px);
    }
  }
  @keyframes bubble-in-below {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  button {
    position: relative;
    width: 28px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-btn);
    color: var(--ink-2);
    font-size: 12px;
  }
  .acc {
    display: none;
    position: absolute;
    right: 2px;
    bottom: 1px;
    font-family: var(--sans);
    font-size: 8px;
    font-weight: 500;
    line-height: 1;
    color: var(--ink-3);
    pointer-events: none;
  }
  .bubble:focus-within .acc {
    display: block;
  }
  button:focus-visible {
    background: var(--bg-hover);
    color: var(--ink);
  }
  button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  button[aria-pressed='true'] {
    color: var(--akari);
  }
  button[aria-disabled='true'] {
    color: var(--ink-3);
    opacity: 0.55;
    cursor: default;
  }
  button[aria-disabled='true']:hover {
    background: none;
    color: var(--ink-3);
  }

  .sep {
    width: 1px;
    height: 16px;
    margin: 0 3px;
    background: var(--line);
  }
  .hint {
    position: absolute;
    left: 50%;
    bottom: calc(100% + 6px);
    transform: translateX(-50%);
    width: max-content;
    max-width: min(340px, 90vw);
    margin: 0;
    padding: 4px 9px;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-radius: 6px;
    font-size: 12px;
    line-height: 1.4;
    color: var(--ink-2);
    text-align: center;
  }
  .hint-below .hint {
    bottom: auto;
    top: calc(100% + 6px);
  }
  @media (prefers-reduced-motion: reduce) {
    .bubble,
    .bubble.below {
      animation: none;
    }
  }
</style>
