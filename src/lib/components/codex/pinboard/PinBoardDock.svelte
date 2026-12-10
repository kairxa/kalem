<script lang="ts">
  import { edgeKindClass, edgeKindLabel, nodeLabel } from '../../../codex/pinboard-geometry';
  import { t } from '../../../i18n';
  import type { BoardEdge, BoardNode, CodexEntry } from '../../../ipc';
  import Icon from '../../ui/Icon.svelte';
  import CodexPortrait from '../CodexPortrait.svelte';

  interface Props {
    node: BoardNode;
    entry: CodexEntry | null;
    rail: boolean;
    edges: readonly BoardEdge[];
    nodeById: ReadonlyMap<string, BoardNode>;
    entries: readonly CodexEntry[];
    onClose: () => void;
    onRemoveEdge: (edgeId: string) => void;
    onNudge: (nodeId: string, dx: number, dy: number) => void;
    onOpenFolio: (entryId: string) => void;
    onStartConnect: (nodeId: string) => void;
    onRemoveNode: (nodeId: string) => void;
  }

  let {
    node,
    entry,
    rail,
    edges,
    nodeById,
    entries,
    onClose,
    onRemoveEdge,
    onNudge,
    onOpenFolio,
    onStartConnect,
    onRemoveNode,
  }: Props = $props();
</script>

<aside class="detail-dock" class:rail-dock={rail} data-testid="pb-detail-dock" aria-label={nodeLabel(node, entries)}>
  <div class="dock-head">
    <div class="dock-id">
      {#if entry}
        <CodexPortrait {entry} size="sm" />
      {/if}
      <h3 class="dock-name">{nodeLabel(node, entries)}</h3>
    </div>
    <button type="button" class="icon-btn sm" aria-label={t('family.close')} onclick={onClose}>
      <Icon name="close" size={12} />
    </button>
  </div>

  {#if edges.length > 0}
    <ul class="dock-list">
      {#each edges as edge (edge.id)}
        {@const otherId = edge.fromNode === node.id ? edge.toNode : edge.fromNode}
        {@const other = nodeById.get(otherId)}
        <li>
          <span class="dock-edge-text">
            <span class="dock-edge-target">{other ? nodeLabel(other, entries) : otherId}</span>
            <span class="dock-edge-meta">
              <span class="edge-dot {edgeKindClass(edge.kalemKind)}"></span>
              {edgeKindLabel(edge.kalemKind)}{edge.label ? ` · ${edge.label}` : ''}
            </span>
          </span>
          <button
            type="button"
            class="dock-unlink"
            data-testid="pb-remove-edge"
            onclick={() => onRemoveEdge(edge.id)}
          >
            {t('pinboard.removeEdge')}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="dock-nudge" role="group" aria-label={t('pinboard.move')}>
    <span class="nudge-label">{t('pinboard.move')}</span>
    <button type="button" class="nudge-btn" aria-label={t('pinboard.moveLeft')} onclick={() => onNudge(node.id, -32, 0)}>←</button>
    <button type="button" class="nudge-btn" aria-label={t('pinboard.moveUp')} onclick={() => onNudge(node.id, 0, -32)}>↑</button>
    <button type="button" class="nudge-btn" aria-label={t('pinboard.moveDown')} onclick={() => onNudge(node.id, 0, 32)}>↓</button>
    <button type="button" class="nudge-btn" aria-label={t('pinboard.moveRight')} onclick={() => onNudge(node.id, 32, 0)}>→</button>
  </div>

  <div class="dock-actions">
    {#if entry}
      <button
        type="button"
        class="primary-btn sm"
        data-testid="pb-open-folio"
        onclick={() => onOpenFolio(entry.id)}
      >
        {t('familyTree.openEntry')}
      </button>
    {/if}
    {#if node.type !== 'group'}
      <button
        type="button"
        class="quiet-btn sm"
        data-testid="pb-connect-btn"
        onclick={() => onStartConnect(node.id)}
      >
        <Icon name="link" size={12} />{t('pinboard.connect')}
      </button>
    {/if}
    <button
      type="button"
      class="quiet-btn sm"
      data-testid="pb-unpin-btn"
      onclick={() => onRemoveNode(node.id)}
    >
      {node.type === 'file' ? t('pinboard.unpin') : t('pinboard.removeItem')}
    </button>
  </div>
</aside>

<style>
  .detail-dock {
    position: absolute;
    left: 16px;
    bottom: 16px;
    width: min(330px, calc(100% - 32px));
    max-height: 54%;
    overflow-y: auto;
    padding: 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--bg-drawer);
    box-shadow: 0 8px 24px color-mix(in oklch, var(--shadow) 32%, transparent);
    display: flex;
    flex-direction: column;
    gap: 10px;
    z-index: 4;
  }
  .detail-dock.rail-dock {
    position: static;
    width: auto;
    max-height: 56%;
    border: 0;
    border-radius: 0;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg-rail);
    box-shadow: none;
    flex-shrink: 0;
  }
  .detail-dock.rail-dock:last-child {
    border-bottom: 0;
    max-height: 100%;
    flex: 1 1 auto;
  }
  .dock-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .dock-id {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .dock-name {
    margin: 0;
    font-family: var(--serif);
    font-size: 16px;
    font-weight: 500;
  }
  .dock-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .dock-list li {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .dock-edge-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .dock-edge-target {
    color: var(--ink);
    font-size: 12.5px;
    line-height: 1.25;
  }
  .dock-edge-meta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-3);
    font-size: 11.5px;
    line-height: 1.3;
  }
  .edge-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex-shrink: 0;
    background: var(--ai);
  }
  .edge-dot.ek-ally { background: var(--koke); }
  .edge-dot.ek-secret { background: var(--fuji); }
  .edge-dot.ek-tension { background: var(--kuchiba); }
  .dock-unlink {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 11.5px;
    cursor: pointer;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .dock-unlink:hover {
    color: var(--ink);
  }
  .dock-nudge {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .nudge-label {
    font-size: 11.5px;
    color: var(--ink-3);
    margin-right: 4px;
  }
  .nudge-btn {
    width: 28px;
    height: 26px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .nudge-btn:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .dock-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding-top: 6px;
    border-top: 1px solid var(--line-soft);
  }
</style>
