<script lang="ts">
  import type { Snippet } from 'svelte';
  import { t } from '../../i18n';
  import { series } from '../../stores/series.svelte';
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
    ...(series.currentSeries || series.needsDeviceSetup
      ? [
          {
            id: 'series',
            label: t('codex.tab.series'),
            active: active === 'series',
            testid: 'codex-tab-series',
            run: () => openCodexTab('series'),
          },
        ]
      : []),
  ]);
</script>

<header class="codex-head room-head" class:compact class:flush>
  <div class="kicker-row">
    <div class="room-kicker kicker">
      <span>{t('codex.title')}</span>
    </div>
    <RoomSwitch label={t('codex.tabsLabel')} testid="codex-switch" {options} />
    {#if count}
      <span class="k-meta">
        <span class="k-dot" aria-hidden="true"></span>
        <span class="k-count" data-testid="cast-count">{count}</span>
      </span>
    {/if}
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
    padding-bottom: 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .codex-head.compact .title-row {
    margin-top: 6px;
  }
  .codex-head.compact .room-title {
    font-size: 26px;
  }
  .kicker-row {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 4px 20px;
    min-height: 22px;
  }
  .k-meta {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    font-size: 12px;
    letter-spacing: 0.09em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .k-dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  :global(html[data-mobile-form='phone']) .k-meta > .k-dot {
    display: none;
  }
  .k-count {
    font-variant-numeric: tabular-nums;
  }
  .title-row {
    display: flex;
    align-items: center;
    justify-content: flex-start;
    flex-wrap: wrap;
    gap: 10px 24px;
    margin-top: 14px;
  }
  .title-row .room-title {
    margin: 0;
  }
  .head-actions {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
