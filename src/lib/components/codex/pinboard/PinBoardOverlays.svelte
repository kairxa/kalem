<script lang="ts">
  import { nodeLabel } from '../../../codex/pinboard-geometry';
  import { t } from '../../../i18n';
  import type { BoardNode, CodexEntry } from '../../../ipc';
  import { mobile } from '../../../mobile/hooks.svelte';
  import Icon from '../../ui/Icon.svelte';

  interface Props {
    connectingNode: BoardNode | null;
    focusNode: BoardNode | null;
    entries: readonly CodexEntry[];
    nodeCount: number;
    hasSelectedNode: boolean;
    stageWidth: number;
    showKin: boolean;
    overflowLeft: boolean;
    overflowRight: boolean;
    fitOverview: boolean;
    zoom: number;
    onCancelConnect: () => void;
    onClearFocus: () => void;
    onOpenTray: () => void;
    onTogglePhoneFit: () => void;
  }

  let {
    connectingNode,
    focusNode,
    entries,
    nodeCount,
    hasSelectedNode,
    stageWidth,
    showKin,
    overflowLeft,
    overflowRight,
    fitOverview,
    zoom,
    onCancelConnect,
    onClearFocus,
    onOpenTray,
    onTogglePhoneFit,
  }: Props = $props();
</script>

{#if connectingNode}
  <div class="connect-chip" data-testid="pb-connecting-chip">
    <span>{t('pinboard.connectingFrom', { name: nodeLabel(connectingNode, entries) })}</span>
    <button type="button" class="chip-clear" onclick={onCancelConnect}>
      {t('pinboard.cancelConnect')}
    </button>
  </div>
{:else if focusNode}
  <div class="focus-chip" data-testid="pb-focus-chip">
    <span>{t('pinboard.focusedOn', { name: nodeLabel(focusNode, entries) })}</span>
    <button type="button" class="chip-clear" data-testid="pb-clear-focus" onclick={onClearFocus}>
      {t('pinboard.clearFocus')}
    </button>
  </div>
{/if}

{#if nodeCount === 0}
  <div class="board-hint" data-testid="pb-empty-board">
    <p>{t('pinboard.emptyBoardHint')}</p>
    <button type="button" class="primary-btn sm" onclick={onOpenTray}>
      {t('pinboard.unpinned')}
    </button>
  </div>
{/if}

{#if overflowLeft}
  <div class="canvas-scrim left" aria-hidden="true"></div>
{/if}
{#if overflowRight}
  <div class="canvas-scrim right" aria-hidden="true"></div>
{/if}

{#if !hasSelectedNode || (!mobile.isPhone && stageWidth >= 520)}
  <div class="pb-legend" aria-hidden="true">
    {#if showKin}
      <span class="leg-item">
        <svg class="leg-svg ek-kin" width="22" height="6" viewBox="0 0 22 6">
          <line x1="1" y1="3" x2="21" y2="3" />
        </svg>
        {t('pinboard.kind.kin')}
      </span>
    {/if}
    <span class="leg-item">
      <svg class="leg-svg ek-ally" width="22" height="6" viewBox="0 0 22 6">
        <line x1="1" y1="3" x2="21" y2="3" />
      </svg>
      {t('pinboard.kind.ally')}
    </span>
    <span class="leg-item">
      <svg class="leg-svg ek-secret" width="22" height="6" viewBox="0 0 22 6">
        <line x1="1" y1="3" x2="21" y2="3" />
      </svg>
      {t('pinboard.kind.secret')}
    </span>
    <span class="leg-item">
      <svg class="leg-svg ek-tension" width="22" height="6" viewBox="0 0 22 6">
        <line x1="1" y1="3" x2="21" y2="3" />
      </svg>
      {t('pinboard.kind.tension')}
    </span>
  </div>
{/if}

{#if mobile.isPhone && !hasSelectedNode && nodeCount > 0}
  <button
    type="button"
    class="floating-fit"
    data-testid="pb-floating-fit"
    aria-pressed={fitOverview}
    aria-label={t('familyTree.fitCluster')}
    onclick={onTogglePhoneFit}
  >
    <Icon name="focus" size={15} />
    <span>{t('familyTree.fitCluster')}</span>
    <span class="fit-pct">{Math.round(zoom * 100)}%</span>
  </button>
{/if}

<style>
  .focus-chip,
  .connect-chip {
    position: absolute;
    top: 12px;
    left: var(--room-x);
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    border-radius: 999px;
    border: 1px solid var(--akari);
    background: var(--bg-drawer);
    color: var(--ink);
    font-size: 12px;
    box-shadow: 0 4px 14px color-mix(in oklch, var(--shadow) 24%, transparent);
  }
  .chip-clear {
    border: 0;
    background: transparent;
    color: var(--akari);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
    padding: 2px 4px;
  }
  .chip-clear:hover {
    text-decoration: underline;
  }
  .chip-clear:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .canvas-scrim {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 44px;
    pointer-events: none;
    z-index: 4;
  }
  .canvas-scrim.left {
    left: 0;
    background: linear-gradient(
      to right,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 82%, transparent) 42%,
      transparent 100%
    );
  }
  .canvas-scrim.right {
    right: 0;
    background: linear-gradient(
      to left,
      var(--bg) 0%,
      color-mix(in oklch, var(--bg) 82%, transparent) 42%,
      transparent 100%
    );
  }
  .floating-fit {
    position: absolute;
    right: 12px;
    bottom: 12px;
    z-index: 4;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 44px;
    min-width: 44px;
    padding: 0 14px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    color: var(--ink);
    font-size: 12.5px;
    font-weight: 500;
    box-shadow: 0 6px 18px color-mix(in oklch, var(--shadow) 28%, transparent);
    cursor: pointer;
  }
  .fit-pct {
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .pb-legend {
    position: absolute;
    right: 16px;
    bottom: 16px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 12px;
    border-radius: 999px;
    border: 1px solid var(--line-soft);
    background: color-mix(in oklch, var(--bg-drawer) 92%, transparent);
    font-size: 11.5px;
    color: var(--ink-2);
    pointer-events: none;
  }
  .leg-item {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .leg-svg {
    flex: none;
    overflow: visible;
  }
  .leg-svg line {
    stroke-width: 2;
    stroke-linecap: round;
  }
  .leg-svg.ek-kin line { stroke: var(--kaki); stroke-dasharray: 9 4; }
  .leg-svg.ek-ally line { stroke: var(--koke); }
  .leg-svg.ek-secret line { stroke: var(--fuji); stroke-dasharray: 5 4; }
  .leg-svg.ek-tension line { stroke: var(--kuchiba); stroke-dasharray: 2.2 4.5; }
  .board-hint {
    position: absolute;
    left: 50%;
    top: 46%;
    transform: translate(-50%, -50%);
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    padding: 20px 24px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    color: var(--ink-2);
    font-size: 13px;
    text-align: center;
  }
  .board-hint p {
    margin: 0;
  }
</style>
