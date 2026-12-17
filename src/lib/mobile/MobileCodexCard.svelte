<script lang="ts">
  import { tick } from 'svelte';
  import { entryKey } from '../codex/kinds';
  import CodexPortrait from '../components/codex/CodexPortrait.svelte';
  import { openEntry } from '../components/codex/open';
  import Icon from '../components/ui/Icon.svelte';
  import { t } from '../i18n';
  import { assets } from '../stores/assets.svelte';
  import { codex, inkOf } from '../stores/codex.svelte';
  import { formatNumber } from '../stores/stats.svelte';
  import { mobile } from './hooks.svelte';

  const req = $derived(mobile.codexCard);
  const entry = $derived(req ? codex.find(req.entryId) : null);
  const found = $derived(entry ? codex.mentions[entry.id] : undefined);
  const appears = $derived(
    !found
      ? null
      : found.length === 0
        ? t('codex.appearsCount0')
        : found.length === 1
          ? t('codex.appearsCount1')
          : t('codex.appearsCount', { n: formatNumber(found.length) }),
  );

  let cardEl = $state<HTMLElement>();
  let dragOffset = $state(0);
  let dragStartY = 0;
  let dragStartTime = 0;
  let dragging = false;
  let openedAt = 0;
  let opener: HTMLElement | null = null;
  let measuredHeight = $state(220);

  const tabletPos = $derived.by(() => {
    if (!req || !mobile.isTabletPortrait || typeof window === 'undefined') return null;
    const width = Math.min(360, window.innerWidth - 32);
    const left = Math.max(16, Math.min(window.innerWidth - width - 16, req.x - width / 2));
    const safeBottom = window.innerHeight - 64 - mobile.kbOffsetPx - 14;
    const maxCardH = Math.max(180, Math.min(380, safeBottom - 24));
    const cardH = Math.min(maxCardH, Math.max(160, measuredHeight));
    const roomBelow = safeBottom - (req.y + 6);
    const roomAbove = req.y - 30 - 16;
    const placeAbove = roomBelow < cardH && roomAbove > roomBelow;
    const top = placeAbove
      ? Math.max(16, req.y - 26 - cardH)
      : Math.max(16, Math.min(safeBottom - cardH, req.y + 6));
    const leaderTop = placeAbove ? Math.round(top + cardH) : Math.round(Math.min(req.y, top));
    const leaderH = placeAbove
      ? Math.max(4, Math.round(req.y - 22 - (top + cardH)))
      : Math.max(4, Math.round(top - leaderTop));
    return {
      left: Math.round(left),
      top: Math.round(top),
      width: Math.round(width),
      maxH: Math.round(maxCardH),
      leaderX: Math.round(req.x),
      leaderTop,
      leaderH,
    };
  });

  $effect(() => {
    if (req && entry) {
      dragOffset = 0;
      openedAt = performance.now();
      void codex.ensureMentions(entry.id);
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      void tick().then(() => {
        if (cardEl) {
          const rect = cardEl.getBoundingClientRect();
          if (rect.height > 0) measuredHeight = rect.height;
        }
        const firstFocus =
          cardEl?.querySelector<HTMLElement>('[data-testid="mobile-codex-close"]') ??
          cardEl?.querySelector<HTMLElement>('button:not([disabled])');
        (firstFocus ?? cardEl)?.focus({ preventScroll: true });
      });
    } else if (opener) {
      const target = opener;
      opener = null;
      if (target.isConnected && !target.closest('.cm-content')) {
        target.focus({ preventScroll: true });
      }
    }
  });

  function onScrimClick(): void {
    if (performance.now() - openedAt < 350) return;
    mobile.closeCodexCard();
  }

  function onGrabDown(e: PointerEvent): void {
    if (mobile.form !== 'phone') return;
    dragging = true;
    dragStartY = e.clientY;
    dragStartTime = performance.now();
    dragOffset = 0;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }

  function onGrabMove(e: PointerEvent): void {
    if (!dragging) return;
    dragOffset = Math.max(0, e.clientY - dragStartY);
  }

  function onGrabUp(e: PointerEvent): void {
    if (!dragging) return;
    dragging = false;
    const dy = Math.max(0, e.clientY - dragStartY);
    const dt = Math.max(1, performance.now() - dragStartTime);
    if (dy > 70 || dy / dt > 0.5) {
      dragOffset = 0;
      mobile.closeCodexCard();
    } else {
      dragOffset = 0;
    }
  }

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      mobile.closeCodexCard();
      return;
    }
    if (e.key !== 'Tab' || !cardEl) return;
    const focusables = Array.from(
      cardEl.querySelectorAll<HTMLElement>('button:not([disabled]), a[href], [tabindex]:not([tabindex="-1"])'),
    );
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const cur = document.activeElement;
    if (e.shiftKey && (cur === first || cur === cardEl || !cardEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (cur === last || cur === cardEl || !cardEl.contains(cur))) {
      e.preventDefault();
      first.focus();
    }
  }

  function open(): void {
    if (!entry) return;
    const id = entry.id;
    opener = null;
    mobile.closeCodexCard();
    void openEntry(id);
  }
</script>

{#if req && entry}
  <div
    class="m-scrim"
    class:clear={mobile.isTabletPortrait}
    role="presentation"
    onclick={onScrimClick}
  ></div>
  {#if tabletPos}
    <div
      class="m-cx-leader c-{inkOf(entry)}"
      aria-hidden="true"
      style="left:{tabletPos.leaderX}px;top:{tabletPos.leaderTop}px;height:{tabletPos.leaderH}px"
    ></div>
  {/if}
  <div
    class="m-cx c-{inkOf(entry)}"
    class:tablet-pop={!!tabletPos}
    class:phone-land={mobile.form === 'phone-land'}
    role="dialog"
    aria-modal="true"
    aria-label={entry.title}
    data-testid="mobile-codex-card"
    data-placement={tabletPos ? 'under-line' : 'thumb'}
    tabindex="-1"
    bind:this={cardEl}
    style={tabletPos
      ? `left:${tabletPos.left}px;top:${tabletPos.top}px;width:${tabletPos.width}px;max-height:${tabletPos.maxH}px`
      : dragOffset > 0
        ? `transform: translateY(${dragOffset}px); transition: none;`
        : undefined}
    onkeydown={onKeydown}
  >
    {#if mobile.form === 'phone'}
      <div
        class="m-grab"
        role="presentation"
        onpointerdown={onGrabDown}
        onpointermove={onGrabMove}
        onpointerup={onGrabUp}
        onpointercancel={() => {
          dragging = false;
          dragOffset = 0;
        }}
      ><i></i></div>
    {/if}
    <div class="m-cx-head">
      <span class="m-cx-kind">{codex.labelFor(entryKey(entry))}</span>
      <button
        type="button"
        class="m-icon"
        aria-label={t('mobile.closeSheet')}
        data-testid="mobile-codex-close"
        onclick={() => mobile.closeCodexCard()}
      >
        <Icon name="close" size={16} />
      </button>
    </div>
    <div class="m-cx-title">
      {#if entry.portrait && assets.has(entry.portrait)}
        <CodexPortrait {entry} size="sm" />
      {/if}
      <h3 class="m-cx-name">{entry.title}</h3>
    </div>
    <div class="m-cx-scroll">
      {#if entry.summary}
        <p class="m-cx-sum">{entry.summary}</p>
      {:else}
        <p class="m-cx-sum none">{t('codex.noSummary')}</p>
      {/if}
    </div>
    <div class="m-cx-foot">
      {#if appears}
        <span class="m-cx-app">{appears}</span>
      {/if}
      <button type="button" class="m-cx-open" data-testid="mobile-codex-open" onclick={open}>
        {t('codex.openEntry')}
      </button>
    </div>
  </div>
{/if}

<style>
  .m-scrim {
    position: fixed;
    inset: 0;
    z-index: 27;
    background: color-mix(in srgb, var(--bg) 32%, transparent);
    animation: m-scrim-in 0.18s var(--ease);
  }
  .m-scrim.clear {
    background: transparent;
  }
  .m-cx-leader {
    position: fixed;
    width: 1px;
    z-index: 29;
    background: color-mix(in oklch, var(--c, var(--kaki)) 65%, transparent);
    pointer-events: none;
  }
  .m-cx {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px));
    max-height: min(56dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 72px));
    z-index: 28;
    padding: 8px 18px 16px;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    box-shadow: 0 -14px 36px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    outline: none;
    transition: transform 0.2s var(--ease);
    animation: m-cx-up 0.22s var(--ease);
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-cx:not(.tablet-pop):not(.phone-land) {
    bottom: calc(var(--mobile-spine-h, 0px) + var(--kb, 0px));
    padding-bottom: calc(16px + var(--safe-bottom-eff, 0px));
    max-height: min(56dvh, calc(100dvh - var(--mobile-spine-h, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 72px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-cx:not(.tablet-pop):not(.phone-land) {
    right: var(--duo-rail-w, var(--safe-right, 84px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-cx:not(.tablet-pop):not(.phone-land) {
    left: var(--duo-rail-w, var(--safe-left, 84px));
  }
  .m-cx.tablet-pop {
    right: auto;
    bottom: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    padding: 14px 18px 14px;
    box-shadow: 0 18px 42px -18px var(--shadow);
    animation: m-cx-pop 0.18s var(--ease);
  }
  .m-cx.phone-land {
    left: auto;
    right: calc(12px + var(--safe-right, 0px));
    width: min(330px, calc(100vw - 96px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 118px);
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - 134px);
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    animation: m-cx-pop 0.2s var(--ease);
  }
  :global(html[data-kb='open']) .m-cx.phone-land {
    bottom: calc(var(--kb, 0px) + 8px);
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - 16px);
    padding: 10px 16px 10px;
  }
  :global(html[data-kb='open']) .m-cx.phone-land .m-cx-name {
    font-size: 19px;
    margin: 2px 0 4px;
  }
  :global(html[data-kb='open']) .m-cx.phone-land .m-cx-scroll {
    margin-bottom: 8px;
  }
  .m-grab {
    flex: none;
    display: grid;
    place-items: center;
    padding: 20px 0;
    margin: -14px 0 -10px;
    touch-action: none;
    cursor: grab;
  }
  .m-grab i {
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
  }
  .m-cx-head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .m-cx-kind {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--c);
  }
  .m-icon {
    min-width: 44px;
    min-height: 44px;
    margin: -10px -10px -10px 0;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .m-cx-title {
    flex: none;
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 4px 0 8px;
  }
  .m-cx-name {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 22px;
    line-height: 1.2;
    color: var(--ink);
  }
  .m-cx-scroll {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    margin-bottom: 12px;
  }
  .m-cx-sum {
    margin: 0;
    font-size: 14px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .m-cx-sum.none {
    font-style: italic;
    color: var(--ink-3);
  }
  .m-cx-foot {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .m-cx-app {
    font-size: 13px;
    color: var(--ink-3);
  }
  .m-cx-open {
    min-height: 44px;
    padding: 0 18px;
    border-radius: var(--radius-lg);
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
    font-size: 14px;
    font-weight: 500;
    margin-left: auto;
  }
  @keyframes m-scrim-in {
    from { opacity: 0; }
  }
  @keyframes m-cx-up {
    from { opacity: 0; transform: translateY(20px); }
  }
  @keyframes m-cx-pop {
    from { opacity: 0; transform: translateY(10px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-scrim,
    .m-cx {
      animation: none;
      transition: none;
    }
  }
</style>
