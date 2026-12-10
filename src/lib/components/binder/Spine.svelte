<script lang="ts">
  import { ariaKeys } from '../../platform';
  import { untrack } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { binder } from '../../stores/binder.svelte';
  import { scopeKey } from '../../stores/board';
  import { board, isBoardView } from '../../stores/board.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { conflicts } from '../../stores/conflicts.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { history } from '../../stores/history.svelte';
  import { project } from '../../stores/project.svelte';
  import { research } from '../../stores/research.svelte';
  import { search } from '../../stores/search.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { deskSection, spineMark } from '../../stores/spine';
  import { ui } from '../../stores/ui.svelte';
  import SpineProgress from '../targets/SpineProgress.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconTile from '../ui/IconTile.svelte';
  import { revealSection } from './reveal';
  import { spineTiles } from './spineTiles';

  let { onhistory, ontimeline }: { onhistory?: () => void; ontimeline?: () => void } = $props();

  const searching = $derived(search.open && settings.contentsOpen);
  const desk = $derived({
    collectionBoard: isBoardView(ui.view) && board.current?.kind === 'collection',
    trashedScene: ui.view === 'write' && !!editorSession.activeId && !!binder.find(editorSession.activeId)?.inTrash,
    codexDesk: (ui.view === 'write' && codex.isEntry(editorSession.activeId)) || ui.view === 'codex' || ui.view === 'names',
    researchDesk: (ui.view === 'write' && research.isNote(editorSession.activeId)) || ui.view === 'research',
  });
  const mark = $derived(
    spineMark({
      history: ui.view === 'history',
      searching,
      contentsOpen: settings.contentsOpen,
      contentsSection: ui.contentsSection,
      ...desk,
    }),
  );
  const current = (section: string) => (mark === section ? 'true' : undefined);
  const goTo = (section: MessageKey) => t('spine.goTo', { section: t(section) });

  $effect(() => {
    void [editorSession.activeId, binder.selectedId, ui.view, board.current && scopeKey(board.current)];
    const shows = deskSection(desk);
    untrack(() => {
      if (ui.contentsPin && ui.contentsPin.section !== shows) ui.unpinSection();
    });
  });

  const badge = $derived(conflicts.count ? (conflicts.count === 1 ? t('conflict.badge1') : t('conflict.badge', { n: formatNumber(conflicts.count) })) : null);

</script>

<aside class="spine" aria-label={t('binder.contents')} inert={ui.focus} data-chrome="spine">
  <button
    class="sp-btn"
    class:on={settings.contentsOpen}
    title={t('binder.toggle')}
    aria-label={t('binder.toggle')}
    aria-expanded={settings.contentsOpen}
    aria-controls="contents"
    data-testid="contents-toggle"
    onclick={() => settings.toggleContents()}
  >
    <Icon name="binder" size={17} />
  </button>
  <div class="sp-rule"></div>
  <button
    class="sp-btn sec"
    title={goTo('binder.manuscript')}
    aria-label={goTo('binder.manuscript')}
    aria-current={current('manuscript')}
    data-testid="spine-manuscript"
    onclick={() => revealSection('manuscript')}
  >
    <IconTile icon="book" tint="book" size="spine" />
  </button>
  <button
    class="sp-btn sec"
    title={goTo('codex.title')}
    aria-label={goTo('codex.title')}
    aria-current={current('codex')}
    data-testid="spine-codex"
    onclick={() => revealSection('codex')}
  >
    <IconTile icon="codex" tint="codex" size="spine" />
  </button>
  <button
    class="sp-btn sec"
    title={goTo('research.title')}
    aria-label={goTo('research.title')}
    aria-current={current('research')}
    data-testid="spine-research"
    onclick={() => revealSection('research')}
  >
    <IconTile icon="paperclip" tint="research" size="spine" />
  </button>
  <button
    class="sp-btn sec"
    title={goTo('collections.title')}
    aria-label={goTo('collections.title')}
    aria-current={current('collections')}
    data-testid="spine-collections"
    onclick={() => revealSection('collections')}
  >
    <IconTile icon="collection" tint="collection" size="spine" />
  </button>
  <button
    class="sp-btn sec"
    title={goTo('binder.trash')}
    aria-label={goTo('binder.trash')}
    aria-current={current('trash')}
    data-testid="spine-trash"
    onclick={() => revealSection('trash')}
  >
    <IconTile icon="trash" tint="trash" size="spine" />
  </button>
  <div class="sp-rule"></div>
  <button
    class="sp-btn sec"
    title={t('search.open')}
    aria-label={t('search.open')}
    aria-keyshortcuts={ariaKeys('Control+Shift+F')}
    aria-pressed={searching}
    aria-current={current('search')}
    data-testid="spine-search"
    onclick={() => {
      if (searching) search.hide();
      else {
        if (!settings.contentsOpen) settings.set('contentsOpen', true);
        search.show();
      }
    }}
  >
    <IconTile icon="search" tint="search" size="spine" />
  </button>
  <button
    class="sp-btn sec"
    title={t('history.open')}
    aria-label={badge ? t('history.openWithConflicts', { conflicts: badge }) : t('history.open')}
    aria-keyshortcuts={ariaKeys('Control+4')}
    aria-current={current('history')}
    data-testid="spine-history"
    onclick={() => {
      if (conflicts.count) history.tab = 'conflicts';
      onhistory?.();
    }}
  >
    <IconTile icon="history" tint="history" size="spine" />
    {#if badge}
      <span class="badge" role="img" aria-label={badge} data-testid="spine-conflicts-badge" data-count={conflicts.count}>{formatNumber(conflicts.count)}</span>
    {/if}
  </button>
  <button
    class="sp-btn sec"
    title={t('timeline.open')}
    aria-label={t('timeline.open')}
    aria-keyshortcuts={ariaKeys('Control+Shift+T')}
    aria-current={ui.view === 'timeline' ? 'page' : undefined}
    data-testid="spine-timeline"
    onclick={() => ontimeline?.()}
  >
    <IconTile icon="timeline" tint="akari" size="spine" />
  </button>
  {#each spineTiles() as tile (tile.id)}
    <button
      class="sp-btn"
      class:on={tile.expanded()}
      title={tile.label()}
      aria-label={tile.label()}
      aria-expanded={tile.expanded()}
      aria-controls={tile.controls}
      data-testid={tile.id}
      onclick={(e) => tile.run(e.currentTarget)}
    >
      <IconTile icon={tile.icon} tint={tile.tint} size="spine" />
    </button>
  {/each}
  {#if project.info}
    <div class="sp-title" title={project.info.title}>{project.info.title}</div>
  {/if}
  <SpineProgress />
</aside>

<style>
  .spine {
    background: var(--bg-rail);
    border-right: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 12px 0 18px;
    gap: 6px;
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
  @media (prefers-reduced-motion: reduce) {
    .spine,
    :global([data-focus='true']) .spine {
      transition: none;
    }
  }
  .sp-btn {
    width: 38px;
    height: 38px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    position: relative;
    color: var(--ink-3);
  }
  .sp-btn:hover,
  .sp-btn.on,
  .sp-btn[aria-current='true'],
  .sp-btn[aria-current='page'] {
    background: var(--bg-raise);
  }
  .sp-btn.sec[aria-current='true']::before,
  .sp-btn.sec[aria-current='page']::before {
    content: '';
    position: absolute;
    left: -11px;
    top: 11px;
    bottom: 11px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .badge {
    position: absolute;
    top: -1px;
    right: -5px;
    height: 16px;
    padding: 0 4px 0 3px;
    border-radius: 999px;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    font-size: 11px;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
    background: var(--bg-rail);
  }
  .badge::before {
    content: '';
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: color-mix(in oklch, var(--kuchiba) 62%, var(--shu));
  }
  :global(#contents .sec[data-flash]) {
    border-radius: 6px;
    animation: section-flash 0.5s ease-out;
  }
  @keyframes -global-section-flash {
    from {
      background-color: var(--selection);
    }
    to {
      background-color: transparent;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(#contents .sec[data-flash]) {
      animation: none;
      background-color: var(--selection);
    }
  }
  .sp-rule {
    width: 20px;
    height: 1px;
    background: var(--line);
    margin: 6px 0;
  }
  .sp-title {
    margin-top: auto;
    writing-mode: vertical-rl;
    transform: rotate(180deg);
    max-height: 50%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--serif);
    font-size: 13px;
    letter-spacing: 0.06em;
    color: var(--ink-2);
  }
</style>
