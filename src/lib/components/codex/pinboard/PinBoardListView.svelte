<script lang="ts">
  import { edgeKindClass, edgeKindLabel, nodeLabel } from '../../../codex/pinboard-geometry';
  import { t } from '../../../i18n';
  import type { BoardEdge, BoardNode, CodexEntry } from '../../../ipc';
  import { resolveBoardEntry } from '../../../stores/boards.svelte';
  import Icon from '../../ui/Icon.svelte';
  import CodexPortrait from '../CodexPortrait.svelte';

  interface Props {
    boardName: string;
    nodes: readonly BoardNode[];
    edges: readonly BoardEdge[];
    nodeById: ReadonlyMap<string, BoardNode>;
    entries: readonly CodexEntry[];
    onDeleteBoard: () => void;
    onRemoveEdge: (edgeId: string) => void;
    onOpenFolio: (entryId: string) => void;
    onStartConnect: (nodeId: string) => void;
    onRemoveNode: (nodeId: string) => void;
  }

  let {
    boardName,
    nodes,
    edges,
    nodeById,
    entries,
    onDeleteBoard,
    onRemoveEdge,
    onOpenFolio,
    onStartConnect,
    onRemoveNode,
  }: Props = $props();
</script>

<div class="list-stage" data-testid="pb-list-view">
  <div class="list-head-row">
    <h2>{boardName}</h2>
    <button
      type="button"
      class="quiet-btn sm danger"
      data-testid="pb-delete-board"
      onclick={onDeleteBoard}
    >
      <Icon name="trash" size={12} />{t('pinboard.deleteBoard')}
    </button>
  </div>

  {#if nodes.length === 0}
    <p class="list-empty">{t('pinboard.emptyBoardHint')}</p>
  {:else}
    <ul class="pb-list">
      {#each nodes as node (node.id)}
        {@const entry = resolveBoardEntry(node, entries)}
        {@const nodeEdges = edges.filter((e) => e.fromNode === node.id || e.toNode === node.id)}
        <li class="pb-list-item" data-testid="pb-list-item" data-node-id={node.id}>
          <div class="pb-list-main">
            {#if entry}
              <CodexPortrait {entry} size="sm" />
            {/if}
            <div>
              <div class="pb-list-title">{nodeLabel(node, entries)}</div>
              <div class="pb-list-meta">
                {node.type} · ({node.x}, {node.y})
              </div>
              {#if nodeEdges.length}
                <div class="pb-list-edges">
                  {#each nodeEdges as edge (edge.id)}
                    {@const otherId = edge.fromNode === node.id ? edge.toNode : edge.fromNode}
                    {@const other = nodeById.get(otherId)}
                    <span class="edge-pill {edgeKindClass(edge.kalemKind)}">
                      <span>{edgeKindLabel(edge.kalemKind)}{edge.label ? `: ${edge.label}` : ''} → {other ? nodeLabel(other, entries) : otherId}</span>
                      <button
                        type="button"
                        class="rel-x"
                        aria-label={t('pinboard.removeEdge')}
                        onclick={() => onRemoveEdge(edge.id)}
                      >
                        <Icon name="close" size={10} />
                      </button>
                    </span>
                  {/each}
                </div>
              {/if}
            </div>
          </div>
          <div class="pb-list-actions">
            {#if entry}
              <button type="button" class="quiet-btn xs" onclick={() => onOpenFolio(entry.id)}>
                {t('familyTree.openEntry')}
              </button>
            {/if}
            <button type="button" class="quiet-btn xs" onclick={() => onStartConnect(node.id)}>
              {t('pinboard.connect')}
            </button>
            <button type="button" class="quiet-btn xs" onclick={() => onRemoveNode(node.id)}>
              {t('pinboard.removeItem')}
            </button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .list-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 24px;
    max-width: 820px;
    margin: 0 auto;
    width: 100%;
  }
  .list-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
    padding-bottom: 10px;
    margin-bottom: 16px;
  }
  .list-head-row h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    font-weight: 500;
  }
  .list-empty {
    color: var(--ink-2);
    font-size: 13px;
  }
  .pb-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .pb-list-item {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 8px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
  }
  .pb-list-main {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    min-width: 0;
  }
  .pb-list-title {
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    color: var(--ink);
  }
  .pb-list-meta {
    font-size: 11.5px;
    color: var(--ink-3);
    margin-top: 2px;
  }
  .pb-list-edges {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .edge-pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg);
    font-size: 11.5px;
    color: var(--ink-2);
  }
  .rel-x {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 24px;
    min-height: 24px;
    border: 0;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
    padding: 0;
    border-radius: var(--radius-pill);
  }
  .pb-list-actions {
    display: flex;
    gap: 6px;
    flex-shrink: 0;
  }
</style>
