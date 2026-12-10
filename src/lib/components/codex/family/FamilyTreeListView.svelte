<script lang="ts">
  import type { FamilyCluster, FamilyGraph } from '../../../codex/family-layout';
  import { t } from '../../../i18n';
  import type { FamilyRelation } from '../../../ipc';
  import { relationText } from '../../../names/family';
  import { formatNumber } from '../../../stores/stats.svelte';
  import Icon from '../../ui/Icon.svelte';
  import CodexPortrait from '../CodexPortrait.svelte';

  interface Props {
    clusters: readonly FamilyCluster[];
    relationsById: FamilyGraph['relationsById'];
    onOpenFolio: (id: string) => void;
    onRemoveLink: (aId: string, bId: string, relation: FamilyRelation) => void;
    onOpenLinkModal: (fromId: string) => void;
  }

  const uid = $props.id();

  let { clusters, relationsById, onOpenFolio, onRemoveLink, onOpenLinkModal }: Props = $props();
</script>

<div class="list-stage" aria-label={t('familyTree.title')} data-testid="ft-list-view">
  {#each clusters as cl (cl.id)}
    <section class="list-cluster" aria-labelledby="{uid}-cl-{cl.id}">
      <div class="list-cluster-head">
        <h2 id="{uid}-cl-{cl.id}">{cl.name}</h2>
        <span class="list-meta">
          {t('familyTree.membersCount', { n: formatNumber(cl.memberIds.length) })} ·
          {t('familyTree.gensCount', { n: formatNumber(cl.generationCount) })}
        </span>
      </div>
      {#each cl.bands as band (band.gen)}
        {@const rowCards = cl.cards.filter((c) => c.gen === band.gen)}
        <div class="list-gen">
          <h3 class="list-gen-label">{t('familyTree.genLabel', { roman: band.roman })}</h3>
          <ul class="list-rows">
            {#each rowCards as card (card.entry.id)}
              {@const rels = relationsById.get(card.entry.id) ?? []}
              <li class="list-row" data-testid="ft-list-row" data-entry-id={card.entry.id}>
                <div class="list-row-main">
                  <CodexPortrait entry={card.entry} size="sm" />
                  <div class="list-row-text">
                    <button type="button" class="list-name" onclick={() => onOpenFolio(card.entry.id)}>
                      {card.entry.title}
                    </button>
                    {#if rels.length}
                      <div class="list-rels">
                        {#each rels as r (r.relation + r.otherId)}
                          <span class="rel-tag">
                            <span>{relationText(r.relation, r.otherTitle)}</span>
                            <button
                              type="button"
                              class="rel-x"
                              aria-label="{t('familyTree.unlink')}: {relationText(r.relation, r.otherTitle)}"
                              onclick={() => onRemoveLink(card.entry.id, r.otherId, r.relation)}
                            >
                              <Icon name="close" size={10} />
                            </button>
                          </span>
                        {/each}
                      </div>
                    {/if}
                  </div>
                </div>
                <button
                  type="button"
                  class="quiet-btn sm"
                  onclick={() => onOpenLinkModal(card.entry.id)}
                >
                  {t('familyTree.linkRelative')}
                </button>
              </li>
            {/each}
          </ul>
        </div>
      {/each}
    </section>
  {/each}
</div>

<style>
  .list-stage {
    flex: 1 1 auto;
    overflow-y: auto;
    padding: 24px;
  }
  .list-cluster {
    max-width: 760px;
    margin: 0 auto 28px;
  }
  .list-cluster-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    border-bottom: 1px solid var(--line);
    padding-bottom: 8px;
    margin-bottom: 14px;
  }
  .list-cluster-head h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 20px;
    font-weight: 500;
  }
  .list-meta {
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .list-gen {
    margin-bottom: 16px;
  }
  .list-gen-label {
    margin: 0 0 8px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .list-rows {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .list-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 12px;
    border-radius: 8px;
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
  }
  .list-row-main {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .list-row-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .list-name {
    border: 0;
    background: transparent;
    color: var(--ink);
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 500;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .list-name:hover {
    text-decoration: underline;
  }
  .list-rels {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .rel-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px 4px 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink-2);
    font-size: 11.5px;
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
  .rel-x:hover {
    color: var(--ink);
  }
</style>
