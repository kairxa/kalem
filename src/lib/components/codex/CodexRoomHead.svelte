<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../i18n';
  import { ui, type CodexSub, type CodexTab } from '../../stores/ui.svelte';
  import RoomSwitch, { type RoomSwitchOption } from '../ui/RoomSwitch.svelte';

  let {
    active,
    title,
    titleId,
    count,
    compact = false,
    flush = false,
    actions,
  }: {
    active: CodexSub;
    title: string;
    titleId: string;
    count?: string;
    compact?: boolean;
    flush?: boolean;
    actions?: Snippet;
  } = $props();

  function openCodexTab(tab: CodexTab) {
    ui.codexTab = tab;
    ui.codexSub = tab;
    ui.view = 'codex';
  }

  function openNames() {
    ui.codexSub = 'names';
    ui.view = 'names';
  }

  const options = $derived<RoomSwitchOption[]>([
    {
      id: 'cast',
      label: t('codex.tab.cast'),
      active: active === 'cast',
      testid: 'codex-tab-cast',
      run: () => openCodexTab('cast'),
    },
    {
      id: 'family',
      label: t('codex.tab.family'),
      active: active === 'family',
      testid: 'codex-tab-family',
      run: () => openCodexTab('family'),
    },
    {
      id: 'pinboard',
      label: t('codex.tab.pinboard'),
      active: active === 'pinboard',
      testid: 'codex-tab-pinboard',
      run: () => openCodexTab('pinboard'),
    },
    {
      id: 'names',
      label: t('names.title'),
      active: active === 'names',
      testid: 'cast-names-open',
      run: openNames,
    },
  ]);
</script>

<header class="codex-head room-head" class:compact class:flush>
  <div class="kicker-row">
    <div class="room-kicker kicker">
      <span>{t('codex.title')}</span>
      {#if count}
        <span class="k-dot" aria-hidden="true"></span>
        <span class="k-count" data-testid="cast-count">{count}</span>
      {/if}
    </div>
    <RoomSwitch label={t('codex.tabsLabel')} testid="codex-switch" {options} />
  </div>
  <div class="title-row">
    <h1 id={titleId} class="room-title">{title}</h1>
    {#if actions}
      <div class="head-actions">
        {@render actions()}
      </div>
    {/if}
  </div>
</header>

<style>
  .codex-head {
    flex: none;
    padding: var(--room-top) var(--room-x-end) 18px var(--room-x);
    background: var(--bg);
  }
  .codex-head.flush {
    padding: 0 0 18px;
    background: transparent;
  }
  .codex-head.compact {
    padding-top: 20px;
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .codex-head.compact .room-title {
    font-size: 26px;
    margin-top: 4px;
  }
  .kicker-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 4px 20px;
    min-height: 22px;
  }
  .k-dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .k-count {
    font-variant-numeric: tabular-nums;
  }
  .title-row {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px 20px;
  }
  .head-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-left: auto;
  }
</style>
