<script lang="ts">
  import { t } from '../../i18n';
  import { countWords } from '../../plan/steps';
  import { project } from '../../stores/project.svelte';
  import { formatCount } from '../../stores/stats.svelte';
  import PlanField from './PlanField.svelte';

  let { which, labelledby }: { which: 'logline' | 'synopsis'; labelledby: string } = $props();

  const info = $derived(project.info);
  let draft = $state('');
</script>

{#if which === 'logline'}
  <PlanField
    multiline
    class="sentence"
    testid="plan-logline"
    {labelledby}
    placeholder={t('plan.loglinePlaceholder')}
    value={info?.logline ?? null}
    bind:draft
    oncommit={(text) => project.setBook({ logline: text || null })}
  />
  <p class="words" data-testid="plan-logline-words">{formatCount(countWords(draft), 'words')}</p>
{:else}
  <figure class="ref">
    <figcaption class="cap">{t('plan.refSentence')}</figcaption>
    {#if info?.logline?.trim()}
      <blockquote data-testid="plan-ref">{info.logline}</blockquote>
    {:else}
      <blockquote class="none" data-testid="plan-ref">{t('plan.refNone')}</blockquote>
    {/if}
  </figure>
  <PlanField
    multiline
    class="paragraph"
    testid="plan-synopsis"
    {labelledby}
    placeholder={t('plan.synopsisPlaceholder')}
    value={info?.synopsis ?? null}
    oncommit={(text) => project.setBook({ synopsis: text || null })}
  />
{/if}

<style>
  :global(.pf.sentence) {
    font-family: var(--serif);
    font-size: 24px;
    line-height: 1.42;
    letter-spacing: -0.004em;
    margin: 0;
    width: 100%;
    padding: 12px 14px;
    min-height: calc(2lh + 24px);
    background: var(--bg-drawer);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
  }
  :global(.pf.paragraph) {
    font-family: var(--serif);
    font-size: 18px;
    line-height: 1.62;
    margin: 0;
    width: 100%;
    padding: 12px 14px;
    min-height: calc(3lh + 24px);
    background: var(--bg-drawer);
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
  }
  .words {
    margin: 10px 0 0;
    font-size: 12px;
    letter-spacing: 0.04em;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .ref {
    margin: 0 0 22px;
    padding: 0 0 0 16px;
    border-left: 2px solid var(--line);
  }
  .cap {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
    margin-bottom: 4px;
  }
  blockquote {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 17px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  blockquote.none {
    color: var(--ink-3);
  }
</style>
