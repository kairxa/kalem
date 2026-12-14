<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { contentsSection } from '../actions/contentsSection';
  import Binder from '../components/binder/Binder.svelte';
  import SearchPanel from '../components/search/SearchPanel.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { t, type MessageKey } from '../i18n';
  import { codex } from '../stores/codex.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { project } from '../stores/project.svelte';
  import { search } from '../stores/search.svelte';
  import { activeRoom, type Room } from '../stores/spine';
  import { ui, type SettingsPage } from '../stores/ui.svelte';
  import { mobile } from './hooks.svelte';

  let {
    onsettings,
    onroom,
    oncloseSearch,
    onescapeSearch,
  }: {
    onsettings: (page?: SettingsPage) => void;
    onroom: (room: Room) => void;
    oncloseSearch: () => void;
    onescapeSearch: () => void;
  } = $props();

  let scrollEl = $state<HTMLElement>();
  let sheetEl = $state<HTMLElement>();
  let vrowEl = $state<HTMLElement>();
  let scrollFadeBottom = $state(false);
  let vrowFadeL = $state(false);
  let vrowFadeR = $state(false);
  let dragOffset = $state(0);

  function syncScrollFade(): void {
    const el = scrollEl;
    if (!el) {
      scrollFadeBottom = false;
      return;
    }
    scrollFadeBottom = el.scrollHeight - el.clientHeight - el.scrollTop > 4;
  }

  function syncVrowFade(): void {
    const el = vrowEl;
    if (!el) {
      vrowFadeL = false;
      vrowFadeR = false;
      return;
    }
    const maxScroll = el.scrollWidth - el.clientWidth;
    vrowFadeL = maxScroll > 2 && el.scrollLeft > 2;
    vrowFadeR = maxScroll > 2 && el.scrollLeft < maxScroll - 2;
  }

  $effect(() => {
    const el = scrollEl;
    if (!mobile.contentsOpen || !el) {
      scrollFadeBottom = false;
      return;
    }
    syncScrollFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncScrollFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });

  $effect(() => {
    const el = vrowEl;
    if (!mobile.contentsOpen || !el) {
      vrowFadeL = false;
      vrowFadeR = false;
      return;
    }
    syncVrowFade();
    const ro = typeof ResizeObserver !== 'undefined' ? new ResizeObserver(syncVrowFade) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  });
  let dragStartY = 0;
  let dragStartTime = 0;
  let dragging = false;
  let opener: HTMLElement | null = null;

  const PHONE_VIEWS: { id: Room; label: MessageKey }[] = [
    { id: 'write', label: 'view.write' },
    { id: 'board', label: 'nav.board' },
    { id: 'plot', label: 'view.plot' },
    { id: 'codex', label: 'codex.title' },
    { id: 'history', label: 'view.history' },
  ];

  const codexDesk = $derived(ui.view === 'write' && codex.isEntry(editorSession.activeId));
  const currentRoom = $derived(activeRoom({ view: ui.view, codexDesk }));

  $effect(() => {
    if (mobile.contentsOpen) {
      dragOffset = 0;
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      void tick().then(() => {
        const firstFocus =
          sheetEl?.querySelector<HTMLElement>('[data-testid="mobile-view-row"] button[aria-current="page"]') ??
          sheetEl?.querySelector<HTMLElement>('[data-testid="binder-node"]') ??
          sheetEl?.querySelector<HTMLElement>('[data-testid="mobile-search-toggle"]') ??
          sheetEl?.querySelector<HTMLElement>('button:not([disabled])');
        (firstFocus ?? sheetEl)?.focus({ preventScroll: true });
      });
    } else if (opener && opener.isConnected && !untrack(() => ui.settingsOpen)) {
      const target = opener;
      opener = null;
      void tick().then(() => target.focus({ preventScroll: true }));
    }
  });

  $effect(() => {
    if (!mobile.contentsOpen || !mobile.contentsTarget || !scrollEl) return;
    const target = mobile.contentsTarget;
    void tick().then(() => {
      if (!scrollEl) return;
      const head = scrollEl.querySelector<HTMLElement>(`[data-section-head="${target}"]`);
      if (head) head.scrollIntoView({ block: 'start' });
    });
  });

  function onGrabDown(e: PointerEvent): void {
    dragging = true;
    dragStartY = e.clientY;
    dragStartTime = e.timeStamp;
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
    const dt = Math.max(1, e.timeStamp - dragStartTime);
    dragOffset = 0;
    if (dy > 80 || dy / dt > 0.5) {
      mobile.closeContents();
    }
  }

  function chooseRoom(room: Room): void {
    opener = null;
    mobile.closeContents();
    mobile.closeNotYet();
    onroom(room);
  }

  function openSnapshotFromContents(): void {
    opener = null;
    mobile.closeContents();
    ui.snapshotOpen = true;
  }

  function openSettingsFromContents(page?: SettingsPage): void {
    opener = null;
    mobile.settingsFromContents = true;
    mobile.closeContents();
    onsettings(page);
  }

  function closeProject(): void {
    opener = null;
    mobile.closeLayers();
    void project.close();
  }

  function onSceneOpened(): void {
    opener = null;
    ui.codexReturn = false;
    mobile.closeNotYet();
    mobile.closeContents();
    editorSession.focus();
  }

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (search.open) {
        search.hide();
        return;
      }
      mobile.closeContents();
      return;
    }
    if (e.key !== 'Tab' || !sheetEl) return;
    const focusables = Array.from(
      sheetEl.querySelectorAll<HTMLElement>(
        'button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
      ),
    ).filter((el) => el.offsetParent !== null);
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const cur = document.activeElement;
    if (e.shiftKey && (cur === first || cur === sheetEl || !sheetEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (cur === last || cur === sheetEl || !sheetEl.contains(cur))) {
      e.preventDefault();
      first.focus();
    }
  }
</script>

{#if mobile.contentsOpen && project.info}
  <div class="m-scrim" role="presentation" data-testid="mobile-contents-scrim" onclick={() => mobile.closeContents()}></div>
  <div
    class="m-contents"
    class:phone-land={mobile.form === 'phone-land'}
    class:tablet={mobile.form === 'tablet'}
    style={dragOffset > 0 ? `transform:translateY(${dragOffset}px)` : undefined}
    bind:this={sheetEl}
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    id="contents"
    aria-label={t('binder.contents')}
    data-testid="contents"
    data-chrome="contents"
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
    <header class="m-head">
      <h2>{t('binder.contents')}</h2>
      <div class="m-head-acts">
        <button
          type="button"
          class="m-icon"
          aria-label={t('mobile.closeSheet')}
          data-testid="mobile-contents-close"
          onclick={() => mobile.closeContents()}
        >
          <Icon name="close" size={16} />
        </button>
      </div>
    </header>

    {#if mobile.isPhone}
      <div
        class="m-vrow"
        class:fade-l={vrowFadeL}
        class:fade-r={vrowFadeR}
        bind:this={vrowEl}
        onscroll={syncVrowFade}
        role="navigation"
        aria-label={t('view.switch')}
        data-testid="mobile-view-row"
      >
        {#each PHONE_VIEWS as v (v.id)}
          {@const on = currentRoom === v.id && !mobile.notYetView}
          <button
            type="button"
            class="m-vchip"
            class:on
            aria-current={on ? 'page' : undefined}
            data-testid="view-tab-{v.id}"
            onclick={() => chooseRoom(v.id)}
          >
            {t(v.label)}
          </button>
        {/each}
      </div>
    {/if}

    <div class="m-body">
      {#if search.open}
        <div class="m-scroll">
          <SearchPanel onclose={oncloseSearch} onescape={onescapeSearch} />
        </div>
      {:else}
        <div class="m-scroll" class:fade-b={scrollFadeBottom} bind:this={scrollEl} onscroll={syncScrollFade} data-sortable-scroll use:contentsSection>
          <Binder onopen={onSceneOpened} />
          <div class="m-close-row">
            <button
              type="button"
              class="m-close-proj"
              data-testid="mobile-snapshot-open"
              onclick={openSnapshotFromContents}
            >
              <Icon name="snapshot" size={15} />
              <span>{t('snapshot.take')}</span>
            </button>
            <button
              type="button"
              class="m-close-proj"
              data-testid="project-close"
              onclick={closeProject}
            >
              <Icon name="book" size={15} />
              <span>{t('project.close')}</span>
            </button>
          </div>
        </div>
      {/if}
    </div>

    <footer class="m-foot" data-testid="mobile-contents-footer">
      <button
        type="button"
        class="m-foot-btn"
        class:on={search.open}
        aria-pressed={search.open}
        data-testid="mobile-search-toggle"
        onclick={() => (search.open ? search.hide() : search.show())}
      >
        <Icon name="search" size={15} />
        <span>{t('search.title')}</span>
      </button>
      <button
        type="button"
        class="m-foot-btn"
        data-testid="help-open"
        onclick={() => openSettingsFromContents('help')}
      >
        <Icon name="help" size={15} />
        <span>{t('settings.pageHelp')}</span>
      </button>
      <button
        type="button"
        class="m-foot-btn"
        data-testid="settings-open"
        onclick={() => openSettingsFromContents()}
      >
        <Icon name="settings" size={15} />
        <span>{t('settings.title')}</span>
      </button>
    </footer>
  </div>
{/if}

<style>
  .m-scrim {
    position: fixed;
    inset: 0;
    z-index: 24;
    background: color-mix(in srgb, var(--bg) 50%, transparent);
    animation: m-scrim-in 0.18s var(--ease);
  }
  .m-contents {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px));
    max-height: min(78dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 24px));
    z-index: 25;
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: 16px 16px 0 0;
    box-shadow: 0 -16px 40px -20px var(--shadow);
    overflow: hidden;
    animation: m-sheet-up 0.24s var(--ease);
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-contents:not(.tablet):not(.phone-land) {
    bottom: calc(var(--mobile-spine-h, 0px) + var(--kb, 0px));
    padding-bottom: var(--safe-bottom-eff, 0px);
    max-height: min(78dvh, calc(100dvh - var(--mobile-spine-h, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 24px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-contents:not(.tablet):not(.phone-land) {
    right: var(--duo-rail-w, var(--safe-right, 84px));
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-contents:not(.tablet):not(.phone-land) {
    left: var(--duo-rail-w, var(--safe-left, 84px));
  }
  .m-contents.tablet {
    top: calc(var(--safe-top, 0px) + 56px);
    right: auto;
    left: calc(14px + var(--safe-left, 0px));
    width: min(400px, calc(100vw - 28px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    bottom: calc(var(--mobile-spine-h, 64px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px) + 12px);
    max-height: none;
    border: 1px solid var(--line);
    border-radius: 14px;
    animation: m-sheet-pop 0.2s var(--ease);
  }
  @media (max-height: 700px) {
    .m-contents.tablet {
      top: calc(var(--safe-top, 0px) + 12px);
    }
  }
  .m-contents.phone-land {
    top: var(--safe-top, 0px);
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px));
    left: calc(72px + var(--safe-left, 0px));
    right: auto;
    width: min(376px, calc(100vw - 88px - var(--safe-left, 0px) - var(--safe-right, 0px)));
    max-height: none;
    border-top: 0;
    border-right: 1px solid var(--line);
    border-radius: 0;
    animation: m-sheet-left 0.22s var(--ease);
  }
  .m-grab {
    flex: none;
    display: grid;
    place-items: center;
    padding: 20px 0;
    margin: -10px 0 -14px;
    touch-action: none;
    cursor: grab;
  }
  .m-grab i {
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--line);
  }
  .m-head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 10px 6px 16px;
    border-bottom: 1px solid var(--line-soft);
  }
  .m-head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 20px;
    color: var(--ink);
  }
  .m-head-acts {
    display: flex;
    align-items: center;
    gap: 2px;
  }
  .m-icon {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
  .m-vrow {
    flex: none;
    display: flex;
    align-items: stretch;
    gap: 0;
    padding: 0 8px;
    min-height: 44px;
    overflow-x: auto;
    border-bottom: 1px solid var(--line-soft);
    scrollbar-width: none;
  }
  .m-vrow.fade-r {
    mask-image: linear-gradient(90deg, #000 calc(100% - 26px), transparent);
    -webkit-mask-image: linear-gradient(90deg, #000 calc(100% - 26px), transparent);
  }
  .m-vrow.fade-l {
    mask-image: linear-gradient(90deg, transparent, #000 26px);
    -webkit-mask-image: linear-gradient(90deg, transparent, #000 26px);
  }
  .m-vrow.fade-l.fade-r {
    mask-image: linear-gradient(90deg, transparent, #000 26px, #000 calc(100% - 26px), transparent);
    -webkit-mask-image: linear-gradient(90deg, transparent, #000 26px, #000 calc(100% - 26px), transparent);
  }
  .m-vrow::-webkit-scrollbar {
    display: none;
  }
  .m-vchip {
    min-width: 44px;
    min-height: 44px;
    padding: 0 8px;
    font-size: 14px;
    color: var(--ink-3);
    white-space: nowrap;
    flex: none;
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }
  .m-vchip.on {
    color: var(--ink);
  }
  .m-vchip.on::after {
    content: '';
    position: absolute;
    left: 8px;
    right: 8px;
    bottom: 0;
    height: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  @media (max-width: 430px) {
    .m-vrow {
      padding: 0 4px;
    }
    .m-vchip {
      padding: 0 6px;
    }
    .m-vchip.on::after {
      left: 6px;
      right: 6px;
    }
  }
  @media (max-width: 395px) {
    .m-vrow {
      padding: 0 2px;
    }
    .m-vchip {
      padding: 0 4px;
      font-size: 13px;
    }
    .m-vchip.on::after {
      left: 4px;
      right: 4px;
    }
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-vrow {
    padding: 0 4px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-vchip {
    padding: 0 5px;
    font-size: 13px;
  }
  :global(html[data-platform='ios'][data-mobile-form='phone']:is([data-duo-rail='trailing'], [data-duo-rail='leading'])) .m-vchip.on::after {
    left: 5px;
    right: 5px;
  }
  .m-body {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .m-scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    scroll-padding-top: 16px;
    padding: 8px 12px 24px;
  }
  .m-scroll.fade-b {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 20px), transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 20px), transparent 100%);
  }
  .m-close-row {
    margin-top: 20px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }
  .m-close-proj {
    width: 100%;
    min-height: 44px;
    padding: 0 8px;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
    color: var(--ink-2);
    border-radius: var(--radius-lg);
    text-align: left;
  }
  .m-foot {
    flex: none;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 4px;
    padding: 4px 8px;
    border-top: 1px solid var(--line-soft);
    background: var(--bg-rail);
  }
  .m-foot-btn {
    min-width: 44px;
    min-height: 44px;
    padding: 0 6px;
    border-radius: var(--radius-lg);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--ink-2);
    white-space: nowrap;
    overflow: hidden;
  }
  .m-foot-btn span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-foot-btn.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  @media (max-width: 340px) {
    .m-foot-btn {
      font-size: 11.5px;
      gap: 4px;
      padding: 0 4px;
    }
  }
  @keyframes m-scrim-in {
    from { opacity: 0; }
  }
  @keyframes m-sheet-up {
    from { opacity: 0; transform: translateY(24px); }
  }
  @keyframes m-sheet-left {
    from { opacity: 0; transform: translateX(-20px); }
  }
  @keyframes m-sheet-pop {
    from { opacity: 0; transform: translateY(12px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-scrim,
    .m-contents {
      animation: none;
    }
  }
</style>
