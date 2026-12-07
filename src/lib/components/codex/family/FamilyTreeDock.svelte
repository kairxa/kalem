<script lang="ts">
  import type { ResolvedRelation } from '../../../codex/family-layout';
  import { capFirst } from '../../../codex/family-viewport';
  import { t } from '../../../i18n';
  import type { CodexEntry, FamilyRelation } from '../../../ipc';
  import { relationText } from '../../../names/family';
  import Icon from '../../ui/Icon.svelte';
  import CodexPortrait from '../CodexPortrait.svelte';

  interface Props {
    entry: CodexEntry;
    rail: boolean;
    relations: readonly ResolvedRelation[];
    onClose: () => void;
    onFocusOther: (otherId: string) => void;
    onRemoveLink: (aId: string, bId: string, relation: FamilyRelation) => void;
    onOpenFolio: (id: string) => void;
    onOpenLinkModal: (fromId: string) => void;
  }

  let {
    entry,
    rail,
    relations,
    onClose,
    onFocusOther,
    onRemoveLink,
    onOpenFolio,
    onOpenLinkModal,
  }: Props = $props();
</script>

<aside class="detail-dock" class:rail-dock={rail} data-testid="ft-detail-dock" aria-label={entry.title}>
  <div class="dock-head">
    <div class="dock-id">
      <CodexPortrait {entry} size="sm" />
      <div>
        <h3 class="dock-name">{entry.title}</h3>
        {#if entry.summary}
          <p class="dock-sum">{entry.summary}</p>
        {/if}
      </div>
    </div>
    <button type="button" class="icon-btn sm" aria-label={t('family.close')} onclick={onClose}>
      <Icon name="close" size={12} />
    </button>
  </div>

  <div class="dock-rels">
    <div class="dock-label">{t('familyTree.relationsHeading')}</div>
    {#if relations.length === 0}
      <p class="dock-empty">{t('familyTree.noTiesYet')}</p>
    {:else}
      <ul class="dock-list">
        {#each relations as r (r.relation + r.otherId)}
          <li>
            <button type="button" class="dock-rel-link" onclick={() => onFocusOther(r.otherId)}>
              {capFirst(relationText(r.relation, r.otherTitle))}
            </button>
            <button
              type="button"
              class="dock-unlink"
              data-testid="ft-unlink-btn"
              data-other-id={r.otherId}
              aria-label="{t('familyTree.unlink')}: {relationText(r.relation, r.otherTitle)}"
              onclick={() => onRemoveLink(entry.id, r.otherId, r.relation)}
            >
              {t('familyTree.unlink')}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="dock-actions">
    <button
      type="button"
      class="primary-btn sm"
      data-testid="ft-open-folio"
      onclick={() => onOpenFolio(entry.id)}
    >
      {t('familyTree.openEntry')}
    </button>
    <button
      type="button"
      class="quiet-btn sm"
      data-testid="ft-dock-link"
      onclick={() => onOpenLinkModal(entry.id)}
    >
      <Icon name="link" size={12} />{t('familyTree.linkRelative')}
    </button>
  </div>
</aside>

<style>
  .detail-dock {
    position: absolute;
    left: 16px;
    bottom: 16px;
    width: min(320px, calc(100% - 32px));
    max-height: 52%;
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
    align-items: flex-start;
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
    color: var(--ink);
  }
  .dock-sum {
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .dock-label {
    font-size: 11px;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--ink-3);
    margin-bottom: 4px;
  }
  .dock-empty {
    margin: 0;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .dock-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .dock-list li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 3px 0;
  }
  .dock-rel-link {
    border: 0;
    background: transparent;
    color: var(--ink-2);
    font-size: 12.5px;
    padding: 0;
    text-align: left;
    cursor: pointer;
  }
  .dock-rel-link:hover {
    color: var(--ink);
    text-decoration: underline;
  }
  .dock-unlink {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    font-size: 11.5px;
    cursor: pointer;
    padding: 2px 4px;
    white-space: nowrap;
    flex-shrink: 0;
  }
  .dock-unlink:hover {
    color: var(--ink);
  }
  .dock-actions {
    display: flex;
    gap: 8px;
    padding-top: 4px;
    border-top: 1px solid var(--line-soft);
  }
</style>
