<script lang="ts">
  import { onMount } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { formatMenuItems, type FormatGroup } from '../../editor/formatItems';
  import { t, type MessageKey } from '../../i18n';
  import { editorSession, SAVE_HINT } from '../../stores/editorSession.svelte';
  import { binder } from '../../stores/binder.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { deskRoom, wideDesk } from '../../stores/media.svelte';
  import { project } from '../../stores/project.svelte';
  import { clip, research } from '../../stores/research.svelte';
  import { revision } from '../../stores/revision.svelte';
  import { ui, type SettingsPage, type TabView } from '../../stores/ui.svelte';
  import { capabilities } from '../../sync/capabilities.svelte';
  import RowMenu from '../binder/RowMenu.svelte';
  import RevisionPill from '../revision/RevisionPill.svelte';
  import Icon from '../ui/Icon.svelte';
  import { update } from '../../update/update.svelte';
  import { appWindow } from './window';
  import { ariaKeys, isMobileOs, os } from '../../platform';
  const FORMAT_MENU: readonly FormatGroup[] = ['format', 'insert', 'review'];

  let {
    onsettings,
    onfocus,
    onview,
    oncompile,
    closeSettings,
  }: { onsettings?: (page?: SettingsPage) => void; onfocus?: () => void; onview?: (view: TabView) => void; oncompile?: () => void; closeSettings?: (target: HTMLElement) => Promise<void> } = $props();

  const formatShown = $derived(!!project.info && ui.view === 'write' && !!editorSession.activeId && !ui.focus);
  const sceneAt = $derived(formatShown && (!wideDesk.matches || deskRoom.tight) && editorSession.activeId ? binder.find(editorSession.activeId) : null);
  const revInBar = $derived(sceneAt?.node.kind === 'doc');
  let formatOpen = $state(false);
  let formatBtn = $state<HTMLButtonElement>();
  $effect(() => {
    if (!formatShown) formatOpen = false;
  });

  function onGear(e: MouseEvent) {
    if (settingsGearInert) return;
    if (ui.settingsOpen && closeSettings) {
      void closeSettings(e.currentTarget as HTMLElement);
      return;
    }
    onsettings?.(update.ready && !ui.settingsOpen ? 'about' : undefined);
  }

  const TABS: { view: TabView; label: MessageKey; key: MessageKey; aria: string }[] = [
    { view: 'write', label: 'view.write', key: 'view.writeKey', aria: ariaKeys('Control+1') },
    { view: 'corkboard', label: 'view.corkboard', key: 'view.corkboardKey', aria: ariaKeys('Control+2') },
    { view: 'outliner', label: 'view.outliner', key: 'view.outlinerKey', aria: ariaKeys('Control+3') },
    { view: 'history', label: 'view.history', key: 'view.historyKey', aria: ariaKeys('Control+4') },
    { view: 'plot', label: 'view.plot', key: 'view.plotKey', aria: ariaKeys('Control+5') },
  ];

  function onTabKey(e: KeyboardEvent, i: number) {
    const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
    if (!step || ui.settingsOpen) return;
    e.preventDefault();
    const next = TABS[(i + step + TABS.length) % TABS.length];
    onview?.(next.view);
    requestAnimationFrame(() => document.querySelector<HTMLElement>(`[data-testid="view-tab-${next.view}"]`)?.focus());
  }

  const otherModal = $derived(
    ui.snapshotOpen ||
      !!collections.editing ||
      !!ui.templatePicker ||
      ui.compileOpen ||
      !!ui.confirm ||
      ui.importOpen ||
      clip.open ||
      !!revision.compare ||
      !!ui.familyPanel ||
      ui.reportOpen ||
      !!ui.codexKindSheet ||
      ui.hasViewModal,
  );
  const modal = $derived(ui.settingsOpen || otherModal);
  const settingsGearInert = $derived(
    otherModal && !(ui.settingsOpen && ui.hasViewModal && !ui.hasLockedViewModal && !ui.confirm && !ui.reportOpen),
  );

  function keepSheetFocus(e: MouseEvent) {
    if (modal) e.preventDefault();
  }

  async function runTool(e: MouseEvent, action: () => void) {
    if (otherModal) return;
    const target = e.currentTarget as HTMLElement;
    if (ui.settingsOpen) await closeSettings?.(target);
    action();
  }

  const tabView = $derived(ui.view === 'plan' ? 'plot' : ui.view);
  const tabStop = $derived(TABS.some((x) => x.view === tabView) ? tabView : TABS[0].view);
  const win = appWindow();
  const active = $derived(editorSession.active);
  let maximized = $state(false);

  const SAVE_LABEL: Record<string, MessageKey> = {
    saved: 'save.saved',
    dirty: 'save.dirty',
    saving: 'save.saving',
    unsaved: 'save.unsaved',
  };

  onMount(() => {
    if (!win) return;
    let gone = false;
    let unlisten: (() => void) | undefined;
    const sync = () =>
      win.isMaximized().then(
        (on) => (maximized = on),
        () => {},
      );
    void sync();
    win.onResized(sync).then(
      (off) => (gone ? off() : (unlisten = off)),
      () => {},
    );
    return () => {
      gone = true;
      unlisten?.();
    };
  });

  const maxLabel = $derived(t(maximized ? 'window.restore' : 'window.maximize'));
</script>

<header class="titlebar" data-tauri-drag-region="deep" data-testid="titlebar" data-chrome="bar">
  <div class="lead" class:has-rev={revInBar} data-tauri-drag-region="deep" inert={ui.focus}>
    <div class="titles" data-tauri-drag-region="deep">
      <div class="mark">Kalem<b>.</b></div>
      {#if update.alpha && isMobileOs()}
        <span class="alpha preview-pill" data-testid="titlebar-alpha">{t('alpha.pill')}</span>
      {:else if update.alpha}
        <button
          class="alpha"
          data-testid="titlebar-alpha"
          title={t('report.pillLabel')}
          aria-label={t('report.pillLabel')}
          aria-haspopup="dialog"
          inert={modal}
          onclick={(e) => ui.openReport(e.currentTarget)}>{t('alpha.pill')}</button
        >
      {/if}
      {#if capabilities.previewCopy}
        <span class="alpha preview-pill" data-tauri-drag-region="deep" data-testid="titlebar-preview">{capabilities.previewCopy.pill}</span>
      {/if}
      {#if project.info}
        <div class="crumb" data-tauri-drag-region="deep" data-testid="crumb">
          <strong title={project.info.title}>{project.info.title}</strong>
          {#if ui.view === 'codex'}
            {@const codexCrumb = ui.codexTab === 'family' ? t('codex.tab.family') : ui.codexTab === 'pinboard' ? t('codex.tab.pinboard') : t('codex.browseTitle')}
            <span class="sep"></span>
            <span class="scene" data-testid="crumb-scene" title={codexCrumb}>{codexCrumb}</span>
          {:else if ui.view === 'names'}
            <span class="sep"></span>
            <span class="scene" data-testid="crumb-scene" title={t('names.title')}>{t('names.title')}</span>
          {:else if ui.view === 'research'}
            {#if research.currentItem}
              <span class="sep"></span>
              <span class="scene" data-testid="crumb-scene" title={research.currentItem.title}>{research.currentItem.title}</span>
            {/if}
          {:else if active}
            <span class="sep"></span>
            <span class="scene" data-testid="crumb-scene" title={active.title}>{active.title}</span>
            <span
              class="save"
              data-state={active.save}
              data-testid="save-state"
              data-error={active.error ?? undefined}
              title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
            >
              <i></i><span>{t(SAVE_LABEL[active.save])}</span>
            </span>
          {/if}
          {#if capabilities.pill}
            {@const Pill = capabilities.pill}
            <Pill {modal} />
          {/if}
        </div>
      {/if}
    </div>
    {#if project.info}
      <div class="tabs" role="tablist" aria-label={t('view.switch')} data-testid="view-tabs" inert={otherModal}>
        {#each TABS as tab, i (tab.view)}
          <button
            class="tab"
            role="tab"
            aria-selected={tabView === tab.view}
            tabindex={!ui.settingsOpen && tabStop === tab.view ? 0 : -1}
            data-testid="view-tab-{tab.view}"
            aria-keyshortcuts={tab.aria}
            title="{t(tab.label)} ({t(tab.key)})"
            onmousedown={keepSheetFocus}
            onclick={(e) => void runTool(e, () => onview?.(tab.view))}
            onkeydown={(e) => onTabKey(e, i)}
          >
            {t(tab.label)}<kbd aria-hidden="true">{t(tab.key)}</kbd>
          </button>
        {/each}
      </div>
    {/if}
    <div class="tools" class:has-rev={revInBar}>
      {#if sceneAt && sceneAt.node.kind === 'doc'}
        <span class="rev"><RevisionPill testid="titlebar-revision" scene={!sceneAt.inTrash} inert={otherModal}
          beforeOpen={ui.settingsOpen ? closeSettings : undefined} compact /></span>
      {/if}
      {#if formatShown}
        <span class="menu-wrap">
          <button
            class="tb-icon"
            bind:this={formatBtn}
            data-testid="format-menu-open"
            inert={otherModal}
            tabindex={ui.settingsOpen ? -1 : undefined}
            title={t('format.menuOpen')}
            aria-label={t('format.menuOpen')}
            aria-haspopup="menu"
            aria-expanded={formatOpen}
            onmousedown={keepSheetFocus}
            onclick={(e) => void runTool(e, () => (formatOpen = !formatOpen))}
          >
            <Icon name="format" size={15} />
          </button>
          {#if formatOpen}
            <RowMenu
              label={t('format.title')}
              testid="format-menu"
              items={formatMenuItems(editorView, { before: (view) => view.focus(), groups: FORMAT_MENU })}
              onclose={() => {
                formatOpen = false;
                formatBtn?.focus();
              }}
            />
          {/if}
        </span>
      {/if}
      {#if project.info && !ui.focus && !isMobileOs()}
        <button
          class="tb-btn compile"
          data-testid="compile-open"
          inert={otherModal}
          tabindex={ui.settingsOpen ? -1 : undefined}
          title={t('compile.open')}
          aria-label={t('compile.open')}
          aria-haspopup="dialog"
          aria-expanded={ui.compileOpen}
          onmousedown={keepSheetFocus}
          onclick={(e) => void runTool(e, () => oncompile?.())}
        >
          <Icon name="compile" size={14} /><span class="txt">{t('compile.open')}</span>
        </button>
      {/if}
      {#if project.info}
        <button
          class="tb-btn close-project"
          data-testid="project-close"
          inert={otherModal}
          tabindex={ui.settingsOpen ? -1 : undefined}
          title={t('project.close')}
          aria-label={t('project.close')}
          onmousedown={keepSheetFocus}
          onclick={(e) => void runTool(e, () => void project.close())}
        >
          <span class="txt">{t('project.close')}</span><span class="ico" aria-hidden="true"><Icon name="leave" size={14} /></span>
        </button>
        <button
          class="tb-icon"
          data-testid="focus-toggle"
          inert={otherModal}
          tabindex={ui.settingsOpen ? -1 : undefined}
          title={t('focus.toggle')}
          aria-label={t('focus.toggle')}
          aria-pressed={ui.focus}
          onmousedown={keepSheetFocus}
          onclick={(e) => void runTool(e, () => onfocus?.())}
        >
          <Icon name="focus" size={15} />
        </button>
      {/if}
      <button
        class="tb-icon"
        data-testid="settings-open"
        data-update={update.ready ? 'ready' : undefined}
        inert={settingsGearInert}
        tabindex={ui.settingsOpen ? -1 : undefined}
        title={t(update.ready ? 'settings.openUpdateReady' : 'settings.open')}
        aria-label={t(update.ready ? 'settings.openUpdateReady' : 'settings.open')}
        aria-haspopup="dialog"
        onmousedown={keepSheetFocus}
        onclick={onGear}
      >
        <Icon name="settings" size={15} />
      </button>
    </div>
  </div>
  {#if win && os !== 'mac' && !isMobileOs()}
    <div class="wc">
      <button title={t('window.minimize')} aria-label={t('window.minimize')} data-testid="window-min" tabindex={modal ? -1 : undefined} onmousedown={keepSheetFocus} onclick={() => win.minimize()}>
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" /></svg>
      </button>
      <button title={maxLabel} aria-label={maxLabel} data-testid="window-max" data-maximized={maximized} tabindex={modal ? -1 : undefined} onmousedown={keepSheetFocus} onclick={() => win.toggleMaximize()}>
        {#if maximized}
          <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 2.5V.5h7v7h-2M.5 2.5h7v7h-7z" /></svg>
        {:else}
          <svg viewBox="0 0 10 10" aria-hidden="true"><rect x=".5" y=".5" width="9" height="9" /></svg>
        {/if}
      </button>
      <button class="x" title={t('window.close')} aria-label={t('window.close')} data-testid="window-close" tabindex={modal ? -1 : undefined} onmousedown={keepSheetFocus} onclick={() => win.close()}>
        <svg viewBox="0 0 10 10" aria-hidden="true"><path d="M.5.5l9 9M9.5.5l-9 9" /></svg>
      </button>
    </div>
  {/if}
</header>

<style>
  :global(html[data-platform='mac']) .titlebar {
    --mac-traffic-room: 72px;
  }
  :global(html[data-platform='mac']) .lead {
    padding-left: var(--mac-traffic-room);
  }

  .titlebar {
    display: flex;
    align-items: center;
    min-width: 0;
    height: var(--titlebar-h);
    background: var(--bg-rail);
    border-bottom: 1px solid var(--line-soft);
    user-select: none;
    position: relative;
    z-index: 5;
    transition:
      background-color 0.45s var(--ease),
      border-color 0.45s var(--ease);
  }
  .lead {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    transition: opacity 0.45s var(--ease);
  }
  .titles {
    display: flex;
    align-items: baseline;
    min-width: 0;
  }
  .mark {
    width: auto;
    padding: 0 14px 0 16px;
    flex: none;
    font-family: var(--serif);
    font-style: italic;
    font-size: 16px;
    color: var(--ink-2);
    letter-spacing: 0.01em;
  }
  .mark b {
    font-weight: 400;
    color: var(--akari);
  }
  .alpha {
    flex: none;
    align-self: center;
    margin: 0 12px 0 -4px;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: 3px;
    font-size: 10px;
    line-height: 15px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .titles:has(:where(button.alpha)) {
    --titlebar-pill-room: 60px;
  }
  .titles:has(.preview-pill) {
    --titlebar-pill-room: 120px;
  }
  .titles:has(.preview-pill) .alpha {
    align-self: baseline;
  }
  .preview-pill {
    color: var(--ink-2);
  }
  button.alpha:hover {
    color: var(--ink-2);
    border-color: var(--ink-3);
  }
  [data-testid='settings-open'][data-update='ready'] {
    position: relative;
  }
  [data-testid='settings-open'][data-update='ready']::after {
    content: '';
    position: absolute;
    top: 5px;
    right: 5px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--akari);
  }
  .crumb {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    max-width: calc(50vw - 80px - var(--mac-traffic-room, 0px) / 2 - 330px - var(--titlebar-pill-room, 0px));
    font-size: 13px;
    color: var(--ink-3);
    white-space: nowrap;
  }
  .crumb strong,
  .crumb .scene {
    align-self: baseline;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .crumb:has(:global([data-testid='sync-state'])) {
    align-items: baseline;
  }
  .crumb:has(:global([data-testid='sync-state'])) .save {
    align-items: baseline;
  }
  .crumb:has(:global([data-testid='sync-state'])) .scene {
    min-width: 40px;
  }
  .crumb strong {
    font-weight: 500;
    color: var(--ink-2);
    flex-shrink: 2;
  }
  .sep {
    align-self: center;
    flex: none;
    width: 1px;
    height: 12px;
    background: var(--line);
  }
  .save {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-left: 6px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .save i {
    align-self: center;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--line);
  }
  .save[data-state='dirty'] i,
  .save[data-state='saving'] i {
    background: var(--ink-3);
  }
  .save[data-state='unsaved'] {
    color: var(--shu);
  }
  .save[data-state='unsaved'] i {
    background: var(--shu);
  }
  .tabs {
    position: absolute;
    left: calc(50% + var(--mac-traffic-room, 0px) / 2);
    top: 0;
    transform: translateX(-50%);
    display: flex;
    gap: 4px;
    height: 100%;
  }
  .tab {
    height: 100%;
    padding: 0 14px;
    font-size: 13px;
    color: var(--ink-3);
    position: relative;
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .tab kbd {
    font-family: var(--sans);
    font-size: 12px;
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .tabs:hover .tab kbd,
  .tab:focus-visible kbd {
    opacity: 0.9;
  }
  .tab:hover {
    color: var(--ink-2);
  }
  .tab[aria-selected='true'] {
    color: var(--ink);
  }
  .tab[aria-selected='true']::after {
    content: '';
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: -1px;
    height: 1px;
    background: var(--akari);
  }
  .tab:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -4px;
    border-radius: 6px;
  }
  .rev {
    display: flex;
    margin-right: 6px;
  }
  .tools {
    flex: none;
    margin-left: auto;
    display: flex;
    align-items: center;
    gap: 2px;
    padding-right: 6px;
  }
  .tb-btn {
    white-space: nowrap;
    font-size: 12px;
    color: var(--ink-3);
    padding: 3px 10px;
    margin-right: 4px;
    border-radius: 5px;
  }
  .compile {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding-left: 8px;
  }
  .compile[aria-expanded='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .tb-icon {
    width: 30px;
    height: 26px;
    display: grid;
    place-items: center;
    border-radius: 6px;
    color: var(--ink-3);
  }
  .menu-wrap {
    position: relative;
    display: flex;
  }
  .close-project .ico {
    display: none;
  }
  .tb-btn:hover,
  .tb-icon:hover,
  .tb-icon[aria-expanded='true'] {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .wc {
    display: flex;
    height: 100%;
    transition: opacity 0.3s var(--ease);
  }
  .wc::before {
    content: '';
    align-self: center;
    width: 1px;
    height: 14px;
    margin-right: 2px;
    background: var(--line-soft);
    transition: opacity 0.3s var(--ease);
  }
  :global([data-focus='true']) .wc::before {
    opacity: 0;
  }
  .wc button {
    width: 46px;
    height: 100%;
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .wc button:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .wc button.x:hover {
    background: var(--close-hover);
    color: #fff;
  }
  .wc svg {
    width: 10px;
    height: 10px;
    stroke: currentColor;
    stroke-width: 1;
    fill: none;
  }

  :global([data-focus='true']) .titlebar {
    background: transparent;
    border-color: transparent;
  }
  :global([data-focus='true']) .lead {
    opacity: 0;
    pointer-events: none;
  }
  :global([data-focus='true']) .wc {
    opacity: 0.35;
  }
  :global([data-focus='true']) .wc:hover,
  :global([data-focus='true']) .wc:focus-within {
    opacity: 1;
  }
  @media (max-width: 1600px) {
    .tab kbd {
      display: none;
    }
    .crumb {
      max-width: calc(50vw - 80px - 215px - var(--titlebar-pill-room, 0px));
    }
    :global(html[data-platform='mac']) .crumb {
      max-width: calc(50vw - 80px - var(--mac-traffic-room, 0px) / 2 - 195px - var(--titlebar-pill-room, 0px));
    }
  }
  @media (min-width: 941px) and (max-width: 1400px) {
    :global(html[data-platform='mac']) .crumb strong {
      flex-shrink: 3;
    }
    :global(html[data-platform='mac']) .crumb .scene {
      min-width: 104px;
    }
  }
  @media (max-width: 1400px) {
    .tools.has-rev .compile,
    .tools.has-rev .close-project {
      width: 30px;
      height: 26px;
      padding: 0;
      margin-right: 0;
      display: grid;
      place-items: center;
      border-radius: 6px;
    }
    .tools.has-rev .compile .txt,
    .tools.has-rev .close-project .txt {
      display: none;
    }
    .tools.has-rev .close-project .ico {
      display: grid;
    }
  }
  @media (max-width: 1380px) {
    :global(html[data-platform='mac']) .crumb {
      max-width: none;
    }
    :global(html[data-platform='mac']) .tabs {
      position: static;
      transform: none;
      flex: none;
      margin-left: auto;
    }
  }
  @media (max-width: 1340px) {
    .crumb {
      max-width: none;
    }
    .tabs {
      position: static;
      transform: none;
      flex: none;
      margin-left: auto;
    }
    .close-project {
      width: 30px;
      height: 26px;
      padding: 0;
      margin-right: 0;
      display: grid;
      place-items: center;
      border-radius: 6px;
    }
    .close-project .txt {
      display: none;
    }
    .close-project .ico {
      display: grid;
    }
  }
  @media (max-width: 1320px) {
    .titles:has(.preview-pill) .crumb strong,
    .titles:has(.preview-pill) .crumb .sep {
      display: none;
    }
  }
  @media (max-width: 1200px) {
    .compile {
      width: 30px;
      height: 26px;
      padding: 0;
      margin-right: 0;
      display: grid;
      place-items: center;
      border-radius: 6px;
    }
    .compile .txt {
      display: none;
    }
  }
  @media (min-width: 1181px) {
    .lead.has-rev .tabs {
      position: static;
      transform: none;
      flex: none;
      gap: 0;
      margin-left: 8px;
    }
    .lead.has-rev .tab {
      padding: 0 9px;
    }
    .lead.has-rev .tab kbd {
      display: none;
    }
    .lead.has-rev .tab[aria-selected='true']::after {
      left: 9px;
      right: 9px;
    }
  }
  @media (max-width: 1180px) {
    .crumb {
      max-width: none;
    }
    .titles:has(.preview-pill) .crumb strong,
    .titles:has(.preview-pill) .crumb .sep {
      display: none;
    }
    .titles:has(.preview-pill) .crumb,
    .crumb:has(:global([data-testid='sync-state'])) {
      gap: 6px;
    }
    .titles:has(.preview-pill) .crumb .scene {
      min-width: 0;
    }
    .titles:has(.preview-pill) .crumb :global([data-testid='sync-state']),
    .crumb:has(:global([data-testid='sync-state'])) :global([data-testid='sync-state']) {
      min-width: 9px;
      margin-left: 0;
    }
    .tabs {
      position: static;
      transform: none;
      flex: none;
      gap: 0;
      margin-left: 8px;
    }
    .tab {
      padding: 0 9px;
    }
    .tab kbd {
      display: none;
    }
    .tab[aria-selected='true']::after {
      left: 9px;
      right: 9px;
    }
  }
  @media (max-width: 1100px) {
    .lead.has-rev .titles:has(.alpha) .crumb:has(:global([data-testid='sync-state'])) strong,
    .lead.has-rev .titles:has(.alpha) .crumb:has(:global([data-testid='sync-state'])) .sep {
      display: none;
    }
  }
  @media (max-width: 1012px) {
    .lead.has-rev .crumb strong,
    .lead.has-rev .crumb .sep {
      display: none;
    }
  }
  @media (max-width: 980px) {
    .titles:has(.preview-pill) button.alpha {
      display: none;
    }
  }
  @media (max-width: 940px) {
    .crumb strong,
    .crumb .sep {
      display: none;
    }
  }
  @media (max-width: 880px) {
    button.alpha {
      display: none;
    }
  }
  @media (max-width: 840px) {
    .preview-pill {
      display: none;
    }
  }
  @media (max-width: 820px) {
    .tab {
      padding: 0 6px;
      font-size: 12px;
    }
    .tab[aria-selected='true']::after {
      left: 6px;
      right: 6px;
    }
  }
  @media (max-width: 780px) {
    .crumb:has(:global([data-testid='sync-state'])) .scene {
      min-width: 0;
    }
  }
  @media (max-width: 760px) {
    .tab {
      padding: 0 5px;
    }
    .tab[aria-selected='true']::after {
      left: 5px;
      right: 5px;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .titlebar,
    .lead,
    .wc,
    .tab kbd {
      transition: none;
    }
  }
</style>
