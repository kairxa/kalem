<script lang="ts">
  import { ariaKeys } from '../../platform';
  import { t } from '../../i18n';
  import { codex } from '../../stores/codex.svelte';
  import { conflicts } from '../../stores/conflicts.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { search } from '../../stores/search.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { activeRoom, type Room } from '../../stores/spine';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import SpineProgress from '../targets/SpineProgress.svelte';
  import Icon from '../ui/Icon.svelte';
  import { spineTiles } from './spineTiles';

  let {
    inert = false,
    contentsOpen = settings.contentsOpen,
    ontoggleContents,
    onsearch,
    onroom,
  }: {
    inert?: boolean;
    contentsOpen?: boolean;
    ontoggleContents?: () => void;
    onsearch?: () => void;
    onroom?: (room: Room) => void;
  } = $props();

  const searching = $derived(search.open && contentsOpen);
  const codexDesk = $derived(ui.view === 'write' && codex.isEntry(editorSession.activeId));
  const room = $derived(activeRoom({ view: ui.view, codexDesk }));
  const badge = $derived(conflicts.count ? (conflicts.count === 1 ? t('conflict.badge1') : t('conflict.badge', { n: formatNumber(conflicts.count) })) : null);
</script>

<nav class="spine" aria-label={t('nav.rooms')} inert={ui.focus || inert} data-chrome="spine">
  <button
    type="button"
    class="sp-btn"
    class:on={contentsOpen}
    title={t('binder.toggle')}
    aria-label={t('binder.toggle')}
    aria-expanded={contentsOpen}
    aria-controls="contents"
    data-testid="contents-toggle"
    onclick={() => (ontoggleContents ? ontoggleContents() : settings.toggleContents())}
  >
    <Icon name="binder" size={16} />
    <span class="sp-lbl" aria-hidden="true">{t('nav.contents')}</span>
  </button>

  <div class="sp-rule" aria-hidden="true"></div>

  <div class="sp-rooms">
    <button
      type="button"
      class="sp-btn room"
      title="{t('nav.write')} ({t('view.writeKey')})"
      aria-label={t('nav.write')}
      aria-keyshortcuts={ariaKeys('Control+1')}
      aria-current={room === 'write' ? 'page' : undefined}
      data-testid="spine-write"
      onclick={() => onroom?.('write')}
    >
      <Icon name="pen" size={16} />
      <span class="sp-lbl" aria-hidden="true">{t('nav.write')}</span>
    </button>

    <button
      type="button"
      class="sp-btn room"
      title="{t('nav.board')} ({t('view.corkboardKey')})"
      aria-label={t('nav.board')}
      aria-keyshortcuts={ariaKeys('Control+2')}
      aria-current={room === 'board' ? 'page' : undefined}
      data-testid="spine-board"
      onclick={() => onroom?.('board')}
    >
      <Icon name="grid" size={16} />
      <span class="sp-lbl" aria-hidden="true">{t('nav.board')}</span>
    </button>

    <button
      type="button"
      class="sp-btn room"
      title="{t('nav.plot')} ({t('view.plotKey')})"
      aria-label={t('nav.plot')}
      aria-keyshortcuts={ariaKeys('Control+5')}
      aria-current={room === 'plot' ? 'page' : undefined}
      data-testid="spine-plot"
      onclick={() => onroom?.('plot')}
    >
      <Icon name="plan" size={16} />
      <span class="sp-lbl" aria-hidden="true">{t('nav.plot')}</span>
    </button>

    <button
      type="button"
      class="sp-btn room"
      title="{t('nav.codex')} ({t('view.codexKey')})"
      aria-label={t('nav.codex')}
      aria-keyshortcuts={ariaKeys('Control+6')}
      aria-current={room === 'codex' ? 'page' : undefined}
      data-testid="spine-codex"
      onclick={() => onroom?.('codex')}
    >
      <Icon name="codex" size={16} />
      <span class="sp-lbl" aria-hidden="true">{t('nav.codex')}</span>
    </button>

    <button
      type="button"
      class="sp-btn room"
      title={t('history.open')}
      aria-label={badge ? t('history.openWithConflicts', { conflicts: badge }) : t('history.open')}
      aria-keyshortcuts={ariaKeys('Control+4')}
      aria-current={room === 'history' ? 'page' : undefined}
      data-testid="spine-history"
      onclick={() => onroom?.('history')}
    >
      <Icon name="history" size={16} />
      <span class="sp-lbl" aria-hidden="true">{t('nav.history')}</span>
      {#if badge}
        <span class="badge" role="img" aria-label={badge} data-testid="spine-conflicts-badge" data-count={conflicts.count}>{formatNumber(conflicts.count)}</span>
      {/if}
    </button>

    <div class="sp-rule" aria-hidden="true"></div>

    <button
      type="button"
      class="sp-btn"
      class:on={searching}
      title={t('search.open')}
      aria-label={t('search.open')}
      aria-keyshortcuts={ariaKeys('Control+Shift+F')}
      aria-pressed={searching}
      data-testid="spine-search"
      onclick={() => {
        if (searching) search.hide();
        else if (onsearch) onsearch();
        else {
          if (!settings.contentsOpen) settings.set('contentsOpen', true);
          search.show();
        }
      }}
    >
      <Icon name="search" size={16} />
      <span class="sp-lbl" aria-hidden="true">{t('nav.search')}</span>
    </button>

    {#each spineTiles() as tile (tile.id)}
      <button
        type="button"
        class="sp-btn"
        class:on={tile.expanded()}
        title={tile.label()}
        aria-label={tile.label()}
        aria-expanded={tile.expanded()}
        aria-controls={tile.controls}
        data-testid={tile.id}
        onclick={(e) => tile.run(e.currentTarget)}
      >
        <Icon name={tile.icon} size={16} />
        <span class="sp-lbl" aria-hidden="true">{tile.label()}</span>
      </button>
    {/each}
  </div>

  {#if project.info}
    <div class="sp-title" title={project.info.title}>{project.info.title}</div>
  {/if}
  <SpineProgress />
</nav>

<style>
  .spine {
    background: var(--bg-rail);
    border-right: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 10px 0 16px;
    gap: 4px;
    min-height: 0;
    position: relative;
    z-index: 3;
    overflow: hidden;
    transition: visibility 0s;
  }
  :global([data-focus='true']) .spine {
    visibility: hidden;
    transition-delay: 0.45s;
  }
  @media (max-width: 520px) {
    .sp-btn {
      width: 44px;
      min-height: 40px;
      padding: 4px 2px;
    }
    .sp-lbl,
    .sp-title {
      display: none;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spine,
    :global([data-focus='true']) .spine {
      transition: none;
    }
  }
  .sp-rooms {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    width: 100%;
    min-height: 0;
    flex: 0 1 auto;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .sp-rooms::-webkit-scrollbar {
    display: none;
  }
  .sp-btn {
    width: 54px;
    min-height: 44px;
    padding: 5px 2px 4px;
    border-radius: var(--radius-btn);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    position: relative;
    flex: none;
    color: var(--ink-3);
    transition:
      color 0.16s var(--ease),
      background-color 0.16s var(--ease);
  }
  .sp-btn:hover {
    color: var(--ink-2);
    background: var(--bg-raise);
  }
  .sp-btn.on {
    color: var(--ink-2);
    background: var(--bg-raise);
  }
  .sp-btn[aria-current='page'] {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .sp-btn[aria-current='page']::before {
    content: '';
    position: absolute;
    left: -7px;
    top: 9px;
    bottom: 9px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .sp-lbl {
    font-size: 10px;
    line-height: 1.1;
    letter-spacing: 0.01em;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .badge {
    position: absolute;
    top: 2px;
    right: 2px;
    height: 15px;
    padding: 0 4px 0 3px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 10.5px;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    background: var(--bg-rail);
  }
  .badge::before {
    content: '';
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: color-mix(in oklch, var(--kuchiba) 62%, var(--shu));
  }
  .sp-rule {
    width: 24px;
    height: 1px;
    flex: none;
    background: var(--line);
    margin: 4px 0;
  }
  .sp-title {
    margin-top: auto;
    padding-top: 8px;
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    min-height: 0;
    flex: 0 1 auto;
    max-height: 40%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--serif);
    font-size: 13px;
    letter-spacing: 0.06em;
    color: var(--ink-2);
  }
  @media (max-height: 760px) {
    .sp-title {
      display: none;
    }
  }
  @media (max-height: 600px) {
    .spine {
      padding: 6px 0 10px;
      gap: 2px;
    }
    .sp-rooms {
      gap: 2px;
    }
    .sp-btn {
      width: 40px;
      min-height: 36px;
      padding: 4px;
    }
    .sp-lbl {
      display: none;
    }
  }
</style>
