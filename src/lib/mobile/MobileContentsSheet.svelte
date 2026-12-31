<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { contentsSection } from '../actions/contentsSection';
  import Binder from '../components/binder/Binder.svelte';
  import SearchPanel from '../components/search/SearchPanel.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { t } from '../i18n';
  import { isMobileOs } from '../platform';
  import { binder } from '../stores/binder.svelte';
  import { chapterFlow } from '../stores/chapterFlow.svelte';
  import { craftLenses } from '../stores/craftLenses.svelte';
  import { cuttings } from '../stores/cuttings.svelte';
  import { editorialModals } from '../stores/editorialModals.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { project } from '../stores/project.svelte';
  import { confirmAndExportBackup } from '../stores/projectBackup';
  import { search } from '../stores/search.svelte';
  import { sceneFind } from '../stores/sceneFind.svelte';
  import { sceneOps } from '../stores/sceneOps.svelte';
  import { series } from '../stores/series.svelte';
  import { ui, type SettingsPage } from '../stores/ui.svelte';
  import { mobile } from './hooks.svelte';

  let {
    onsettings,
    oncloseSearch,
    onescapeSearch,
  }: {
    onsettings: (page?: SettingsPage) => void;
    oncloseSearch: () => void;
    onescapeSearch: () => void;
  } = $props();

  let scrollEl = $state<HTMLElement>();
  let sheetEl = $state<HTMLElement>();
  let scrollFadeBottom = $state(false);
  let dragOffset = $state(0);

  function syncScrollFade(): void {
    const el = scrollEl;
    if (!el) {
      scrollFadeBottom = false;
      return;
    }
    scrollFadeBottom = el.scrollHeight - el.clientHeight - el.scrollTop > 4;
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

  let dragStartY = 0;
  let dragStartTime = 0;
  let dragging = false;
  let opener: HTMLElement | null = null;

  $effect(() => {
    if (mobile.contentsOpen) {
      dragOffset = 0;
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      void tick().then(() => {
        const firstFocus =
          mobile.form === 'phone-land'
            ? (sheetEl?.querySelector<HTMLElement>('[data-testid="binder-node"]') ??
                sheetEl?.querySelector<HTMLElement>('[data-testid="mobile-search-toggle"]') ??
                sheetEl?.querySelector<HTMLElement>('button:not([disabled])'))
            : (sheetEl?.querySelector<HTMLElement>('[data-testid="mobile-search-toggle"]') ??
                sheetEl?.querySelector<HTMLElement>('[data-testid="binder-node"]') ??
                sheetEl?.querySelector<HTMLElement>('button:not([disabled])'));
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
      if (target === 'manuscript') {
        if (mobile.form === 'phone-land') {
          const head = scrollEl.querySelector<HTMLElement>('[data-section-head="manuscript"]');
          if (head) head.scrollIntoView({ block: 'start' });
          else scrollEl.scrollTop = 0;
        } else {
          scrollEl.scrollTop = 0;
        }
        syncScrollFade();
        return;
      }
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

  function openSnapshotFromContents(): void {
    opener = null;
    mobile.closeContents();
    ui.snapshotOpen = true;
  }

  function openSceneFindFromContents(): void {
    opener = null;
    mobile.closeContents();
    if (ui.view !== 'write') ui.view = 'write';
    sceneFind.openBar({ replace: false });
  }

  function openLensFromContents(): void {
    opener = null;
    mobile.closeContents();
    if (ui.view !== 'write') ui.view = 'write';
    ui.lensPopoverOpen = true;
  }

  function openWebCopyFromContents(): void {
    const id = editorSession.activeId;
    if (!id) return;
    opener = null;
    mobile.closeContents();
    editorialModals.openWebCopy({ kind: 'scene', id });
  }

  function openCuttingsFromContents(): void {
    opener = null;
    mobile.closeContents();
    if (ui.view !== 'write') ui.view = 'write';
    void cuttings.openDrawer(undefined, { compact: true });
  }

  function openSplitFromContents(): void {
    opener = null;
    mobile.closeContents();
    if (ui.view !== 'write') ui.view = 'write';
    sceneOps.openSplitModal();
  }

  function openChapterFlowFromContents(): void {
    opener = null;
    mobile.closeContents();
    if (ui.view !== 'write') ui.view = 'write';
    void chapterFlow.openForActiveScene();
  }

  function saveBackupFromContents(): void {
    opener = null;
    mobile.closeContents();
    confirmAndExportBackup(() => project.exportBackup());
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

  function onSceneOpened(id?: string): void {
    opener = null;
    ui.codexReturn = false;
    mobile.closeNotYet();
    mobile.closeContents();
    if (!id || binder.find(id)?.node.doc_type !== 'comic') editorSession.focus();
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
    style={dragOffset > 0 ? `transform:translateY(${dragOffset}px);transition:none` : undefined}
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
      <h2 data-testid="mobile-contents-book-title">{project.info.title}</h2>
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
    <div class="m-body">
      {#if search.open}
        <div class="m-scroll">
          <SearchPanel onclose={oncloseSearch} onescape={onescapeSearch} />
        </div>
      {:else}
        {@const inLiveEditor = ui.view === 'write' && !!editorSession.activeId && !ui.comicFullMode && !chapterFlow.open}
        {@const activeHit = editorSession.activeId ? binder.find(editorSession.activeId) : null}
        {@const isLiveProse = Boolean(
          inLiveEditor &&
            activeHit &&
            !activeHit.inTrash &&
            activeHit.node.kind === 'doc' &&
            activeHit.node.doc_type !== 'comic' &&
            activeHit.node.doc_type !== 'vn',
        )}
        {@const siblings = series.siblingBooks.filter((b) => b.status === 'available')}
        <div class="m-scroll" class:fade-b={scrollFadeBottom} bind:this={scrollEl} onscroll={syncScrollFade} data-sortable-scroll use:contentsSection>
          <div class="m-acts-wrap" data-testid="mobile-book-bar">
            <div class="m-act-group" role="group" aria-label={t('titlebar.sectionBook')}>
              <span class="m-act-head">{t('titlebar.sectionBook')}</span>
              <div class="m-act-row">
                <button
                  type="button"
                  class="m-book-act"
                  aria-label={`${t('mobile.allBooks')} — ${t('project.close')}`}
                  data-testid="project-close"
                  onclick={closeProject}
                >
                  <Icon name="leave" size={14} />
                  <span>{t('mobile.allBooks')}</span>
                </button>
                <button
                  type="button"
                  class="m-book-act"
                  data-testid="mobile-snapshot-open"
                  onclick={openSnapshotFromContents}
                >
                  <Icon name="snapshot" size={14} />
                  <span>{t('mobile.snapshotShort')}</span>
                </button>
                <button
                  type="button"
                  class="m-book-act"
                  data-testid="mobile-series-open"
                  onclick={() => {
                    opener = null;
                    mobile.closeContents();
                    series.openModal();
                  }}
                >
                  <Icon name="series" size={14} />
                  <span>{t('series.short')}</span>
                </button>
                <button
                  type="button"
                  class="m-book-act"
                  data-testid="mobile-cuttings-open"
                  onclick={openCuttingsFromContents}
                >
                  <Icon name="scissors" size={14} />
                  <span>{t('cuttings.title')}</span>
                </button>
                {#if isMobileOs()}
                  <button
                    type="button"
                    class="m-book-act"
                    data-testid="mobile-backup-save"
                    disabled={project.busy}
                    onclick={saveBackupFromContents}
                  >
                    <Icon name="compile" size={14} />
                    <span>{t('mobile.backupShort')}</span>
                  </button>
                {/if}
                {#each siblings.slice(0, 3) as b (b.project_id)}
                  <button
                    type="button"
                    class="m-book-act"
                    data-testid="mobile-series-book-{b.project_id}"
                    onclick={() => {
                      opener = null;
                      mobile.closeContents();
                      void project.open(b.path);
                    }}
                  >
                    <Icon name="book" size={14} />
                    <span>{b.book_number ? `${b.book_number}. ${b.title}` : b.title}</span>
                  </button>
                {/each}
              </div>
            </div>
            {#if inLiveEditor}
              <div class="m-act-group" role="group" aria-label={t('titlebar.sectionScene')}>
                <span class="m-act-head">{t('titlebar.sectionScene')}</span>
                <div class="m-act-row">
                  <button
                    type="button"
                    class="m-book-act"
                    data-testid="mobile-scene-find-open"
                    onclick={openSceneFindFromContents}
                  >
                    <Icon name="search" size={14} />
                    <span>{t('sceneFind.short')}</span>
                  </button>
                  {#if craftLenses.activeDocIsProse}
                    <button
                      type="button"
                      class="m-book-act"
                      data-testid="mobile-lens-open"
                      onclick={openLensFromContents}
                    >
                      <Icon name="lens" size={14} />
                      <span>{t('lenses.title')}</span>
                    </button>
                  {/if}
                  {#if isLiveProse}
                    <button
                      type="button"
                      class="m-book-act"
                      data-testid="mobile-web-copy-open"
                      onclick={openWebCopyFromContents}
                    >
                      <Icon name="copy" size={14} />
                      <span>{t('webCopy.short')}</span>
                    </button>
                    <button
                      type="button"
                      class="m-book-act"
                      data-testid="mobile-split-open"
                      onclick={openSplitFromContents}
                    >
                      <Icon name="split" size={14} />
                      <span>{t('sceneOps.splitShort')}</span>
                    </button>
                    <button
                      type="button"
                      class="m-book-act"
                      data-testid="mobile-chapter-flow-open"
                      onclick={openChapterFlowFromContents}
                    >
                      <Icon name="flow" size={14} />
                      <span>{t('chapterFlow.action')}</span>
                    </button>
                  {/if}
                </div>
              </div>
            {/if}
          </div>
          <Binder onopen={onSceneOpened} />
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
    z-index: 27;
    background: color-mix(in srgb, var(--bg) 50%, transparent);
    animation: m-scrim-in 0.18s var(--ease);
  }
  .m-contents {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px));
    max-height: min(78dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 24px));
    z-index: 28;
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    box-shadow: 0 -16px 40px -20px var(--shadow);
    overflow: hidden;
    transition: transform 0.2s var(--ease);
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
    border-radius: var(--radius-sheet-float);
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
    gap: 8px;
    padding: 6px 10px 6px 16px;
    border-bottom: 1px solid var(--line-soft);
  }
  .m-head h2 {
    margin: 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 20px;
    color: var(--ink);
  }
  .m-acts-wrap {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 6px 12px 8px;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg-rail);
  }
  .m-act-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .m-act-head {
    font-size: 11px;
    font-weight: 500;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-act-row {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 6px;
    overflow-x: auto;
    scrollbar-width: none;
    margin: -4px 0 -4px -4px;
    padding: 4px 22px 4px 4px;
    -webkit-mask-image: linear-gradient(to right, #000 calc(100% - 20px), transparent);
    mask-image: linear-gradient(to right, #000 calc(100% - 20px), transparent);
  }
  .m-act-row::-webkit-scrollbar {
    display: none;
  }
  .m-book-act {
    flex: none;
    max-width: 220px;
    min-width: 0;
    min-height: 44px;
    padding: 0 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-drawer);
    color: var(--ink-2);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    white-space: nowrap;
  }
  .m-book-act span {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .m-book-act:active:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-book-act:disabled {
    opacity: 0.5;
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
    padding: 0 12px 24px;
  }
  .m-scroll.fade-b {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 20px), transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, #000 calc(100% - 20px), transparent 100%);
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
      transition: none;
    }
  }
</style>
