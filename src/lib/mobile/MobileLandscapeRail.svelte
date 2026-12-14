<script lang="ts">
  import type { Component } from 'svelte';
  import type { FormatItem } from '../editor/formatItems';
  import { t } from '../i18n';
  import { editorSession, SAVE_HINT } from '../stores/editorSession.svelte';
  import { notes } from '../stores/notes.svelte';
  import { project } from '../stores/project.svelte';
  import { settings } from '../stores/settings.svelte';
  import type { Room } from '../stores/spine';
  import { stats } from '../stores/stats.svelte';
  import { ui } from '../stores/ui.svelte';
  import Icon from '../components/ui/Icon.svelte';
  import IconTile from '../components/ui/IconTile.svelte';
  import { mobile } from './hooks.svelte';
  import MobileFormatButton from './MobileFormatButton.svelte';
  import { isActiveFormatItem, isEnabledFormatItem, runSpineFormat, SAVE_LABEL } from './spineFormat';

  let {
    syncPill = null,
    room,
    spineInert,
    sheetOpen,
    turned,
    landItems,
    formatTick,
    progressPct,
    marginDisabled,
    onfocus,
    onroom,
    ontick,
  }: {
    syncPill?: Component | null;
    room: Room | null;
    spineInert: boolean;
    sheetOpen: boolean;
    turned: boolean;
    landItems: readonly FormatItem[];
    formatTick: number;
    progressPct: number;
    marginDisabled: boolean;
    onfocus: () => void;
    onroom: (room: Room) => void;
    ontick: () => void;
  } = $props();

  const active = $derived(editorSession.active);
  const hasComment = $derived(notes.comments.length > 0);
  const codexActive = $derived(room === 'codex' && !mobile.notYetView);

  function openCodex(): void {
    if (ui.hasViewModal) return;
    mobile.closeLayers();
    onroom('codex');
  }
</script>

{#if project.info}
  <nav class="m-rail" aria-label={t('nav.rooms')} data-testid="mobile-spine" data-mode="rail" inert={spineInert}>
    <div class="m-rail-title">{project.info.title}</div>
    <button
      type="button"
      class="m-btn"
      class:on={mobile.contentsOpen}
      tabindex={sheetOpen ? -1 : undefined}
      aria-label={t('binder.contents')}
      aria-expanded={mobile.contentsOpen}
      aria-controls="contents"
      data-testid="contents-toggle"
      onclick={() => (mobile.contentsOpen ? mobile.closeContents() : mobile.openContents('manuscript'))}
    >
      <Icon name="binder" size={18} />
    </button>
    <button
      type="button"
      class="m-btn"
      class:on={codexActive}
      class:room-on={codexActive}
      tabindex={sheetOpen ? -1 : undefined}
      aria-label={t('codex.title')}
      aria-current={codexActive ? 'page' : undefined}
      data-testid="mobile-codex-toggle"
      onclick={openCodex}
    >
      <Icon name="codex" size={18} />
    </button>
    <div class="m-rule"></div>
    <button
      type="button"
      class="m-btn"
      tabindex={sheetOpen ? -1 : undefined}
      aria-label={t('focus.label')}
      aria-pressed={ui.focus}
      data-testid="focus-toggle"
      onclick={onfocus}
    >
      <Icon name="focus" size={18} />
    </button>
  </nav>

  {#if ui.view === 'write'}
    <div class="m-rcluster" data-testid="mobile-right-cluster" inert={spineInert}>
      {#if turned}
        <div class="m-pad" role="toolbar" aria-label={t('format.bubble')} data-testid="mobile-format-bar">
          {#each landItems as item (item.id)}
            <MobileFormatButton
              {item}
              active={isActiveFormatItem(item, formatTick)}
              enabled={isEnabledFormatItem(item, formatTick)}
              onrun={() => runSpineFormat(item, { onTick: ontick })}
            />
          {/each}
        </div>
      {:else}
        <div class="m-mid">
          {#if active}
            {#if active.save === 'unsaved' && !active.orphan}
              {@const hint = `${t(SAVE_LABEL.unsaved)} — ${t(SAVE_HINT[active.error ?? 'locked'])} ${t('save.retry')}`}
              <button
                type="button"
                class="m-save m-save-retry"
                data-state="unsaved"
                data-testid="save-state"
                data-error={active.error ?? undefined}
                tabindex={sheetOpen ? -1 : undefined}
                title={hint}
                aria-label={hint}
                onclick={() => void editorSession.flushAll()}
              >
                <i></i><span>{t(SAVE_LABEL.unsaved)}</span>
              </button>
            {:else}
              <span
                class="m-save"
                data-state={active.save}
                data-testid="save-state"
                data-error={active.error ?? undefined}
                title={active.save === 'unsaved' ? t(SAVE_HINT[active.error ?? 'locked']) : undefined}
              >
                <i></i><span>{t(SAVE_LABEL[active.save])}</span>
              </span>
            {/if}
          {/if}
          {#if syncPill}
            {@const Pill = syncPill}
            <Pill modal={false} />
          {/if}
          {#if settings.showTargets}
            <div class="m-bar" aria-hidden="true"><span style:width="{progressPct}%"></span></div>
            <span class="m-sess" data-testid="mobile-session-count">{stats.sessionText}</span>
          {/if}
        </div>
        <button
          type="button"
          class="m-btn"
          class:on={mobile.marginOpen}
          disabled={marginDisabled}
          tabindex={sheetOpen ? -1 : undefined}
          aria-label={t('margin.header')}
          aria-expanded={mobile.marginOpen}
          data-testid="mobile-margin-toggle"
          onclick={() => (mobile.marginOpen ? mobile.closeMargin() : mobile.openMargin())}
        >
          <IconTile icon="aside" tint="aside" size="spine" />
          {#if hasComment}
            <span class="m-dot" aria-hidden="true" data-testid="mobile-margin-dot"></span>
          {/if}
        </button>
      {/if}
    </div>
  {/if}
{/if}

<style>
  .m-rail {
    position: fixed;
    left: 0;
    top: 0;
    bottom: var(--kb, 0px);
    width: calc(72px + var(--safe-left, 0px));
    box-sizing: border-box;
    z-index: 26;
    background: var(--bg-rail);
    border-right: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: flex-start;
    gap: 6px;
    padding: calc(12px + var(--safe-top, 0px)) 0 calc(12px + var(--safe-bottom-eff, 0px)) var(--safe-left, 0px);
    overflow-y: auto;
    scrollbar-width: none;
    user-select: none;
  }
  .m-rail::-webkit-scrollbar {
    display: none;
  }
  .m-rail-title {
    flex: 0 1 auto;
    min-height: 0;
    margin-bottom: auto;
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--serif);
    font-size: 13px;
    color: var(--ink-2);
    mask-image: linear-gradient(to top, transparent, #000 18px);
    -webkit-mask-image: linear-gradient(to top, transparent, #000 18px);
  }
  .m-btn {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    position: relative;
    color: var(--ink-2);
    flex: none;
    -webkit-tap-highlight-color: transparent;
  }
  .m-btn:disabled {
    opacity: 0.36;
  }
  .m-btn.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-btn.room-on {
    color: var(--akari);
  }
  .m-btn.room-on::before {
    content: '';
    position: absolute;
    left: -14px;
    top: 10px;
    bottom: 10px;
    width: 2px;
    border-radius: 0 2px 2px 0;
    background: var(--akari);
  }
  .m-dot {
    position: absolute;
    top: 8px;
    right: 8px;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--shu);
  }
  .m-rule {
    width: 24px;
    height: 1px;
    background: var(--line);
    margin: 4px 0;
  }
  .m-rcluster {
    position: fixed;
    right: calc(12px + var(--safe-right, 0px));
    bottom: calc(var(--kb, 0px) + var(--safe-bottom-eff, 0px) + 12px);
    z-index: 22;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 8px;
    max-width: 170px;
  }
  .m-mid {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    text-align: right;
    gap: 2px;
    min-width: 0;
  }
  .m-save {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    line-height: 18px;
    height: 18px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  .m-save i {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    display: none;
  }
  .m-save[data-state='dirty'] i {
    display: inline-block;
    background: var(--ink-3);
  }
  .m-save[data-state='saving'] i {
    display: inline-block;
    background: var(--akari);
  }
  .m-save[data-state='unsaved'] {
    color: var(--shu);
  }
  .m-save[data-state='unsaved'] i {
    display: inline-block;
    background: var(--shu);
  }
  .m-save-retry {
    position: relative;
    cursor: pointer;
    border-radius: var(--radius-sm);
  }
  .m-save-retry::after {
    content: '';
    position: absolute;
    inset: -13px -8px;
  }
  .m-save-retry:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .m-bar {
    width: 104px;
    max-width: 100%;
    height: 1px;
    border-radius: 2px;
    background: color-mix(in oklch, var(--ink-3) 40%, transparent);
    position: relative;
    pointer-events: none;
  }
  .m-bar span {
    display: block;
    height: 2px;
    margin-top: -0.5px;
    border-radius: 2px;
    background: var(--akari);
  }
  .m-sess {
    font-size: 12px;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 100%;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }
  .m-pad {
    display: grid;
    grid-template-columns: repeat(3, 44px);
    gap: 4px;
    padding: 6px;
    border-radius: 12px;
    background: var(--bg-rail);
    border: 1px solid var(--line-soft);
  }
  @media (max-height: 420px) {
    .m-rail-title {
      display: none;
    }
    .m-rail {
      justify-content: safe center;
    }
  }
  :global(html[data-kb='open']) .m-rail {
    justify-content: safe center;
    gap: 2px;
    padding: calc(2px + var(--safe-top, 0px)) 0 2px var(--safe-left, 0px);
  }
  :global(html[data-kb='open']) .m-rail-title,
  :global(html[data-kb='open']) .m-rail .m-rule {
    display: none;
  }
  @media (max-height: 380px) {
    :global(html[data-kb='open']) .m-rcluster {
      bottom: calc(var(--kb, 0px) + 4px);
    }
    :global(html[data-kb='open']) .m-rcluster .m-mid {
      display: none;
    }
  }
</style>
