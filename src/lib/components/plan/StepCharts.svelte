<script lang="ts">
  import { t } from '../../i18n';
  import type { CodexEntry, JsonValue } from '../../ipc';
  import { characterEntries } from '../../plan/steps';
  import { codex, KIND_ICON } from '../../stores/codex.svelte';
  import { sameValue } from '../../stores/fields';
  import { entryFieldText, entryFieldValue, fieldLabel } from '../codex/fields';
  import { openEntry } from '../codex/open';
  import IconTile from '../ui/IconTile.svelte';
  import PlanField from './PlanField.svelte';

  let { ongo }: { ongo: (step: 3) => void } = $props();

  const uid = $props.id();
  const chars = $derived(characterEntries(codex.entries));

  const same = (old: JsonValue | undefined) => (text: string) => sameValue(entryFieldValue(old, text), old ?? null);
  const commit = (e: CodexEntry, key: string) => (text: string) => codex.setField(e.id, key, entryFieldValue(e.meta[key], text));
</script>

{#if !chars.length}
  <div class="empty" data-testid="plan-empty" data-step="5">
    <p>{t('plan.empty.5')}</p>
    <button class="go" onclick={() => ongo(3)}>{t('plan.toStep3')}</button>
  </div>
{/if}
<div class="charts">
  {#each chars as e (e.id)}
    {@const keys = Object.keys(e.meta)}
    <section class="chart" data-testid="plan-chart" data-entry-id={e.id} aria-labelledby="{uid}-{e.id}">
      <header class="who">
        <IconTile icon={KIND_ICON.character} tint={e.tint ?? KIND_ICON.character} />
        <h3 class="name" id="{uid}-{e.id}" data-testid="plan-chart-name">{e.title}</h3>
        <button class="tool" data-testid="plan-chart-open" aria-label={t('plan.openSheetOf', { name: e.title })} onclick={() => void openEntry(e.id)}>{t('plan.openSheet')}</button>
      </header>
      {#if keys.length}
        <div class="grid">
          {#each keys as key (key)}
            {@const shown = entryFieldText(e.meta[key])}
            <label class="lab" for="{uid}-{e.id}-{key}">{fieldLabel(key)}</label>
            {#if shown.editable}
              <PlanField
                id="{uid}-{e.id}-{key}"
                class="cf"
                testid="plan-chart-field"
                {key}
                placeholder="—"
                value={shown.text}
                same={same(e.meta[key])}
                oncommit={commit(e, key)}
              />
            {:else}
              <input id="{uid}-{e.id}-{key}" class="ro" data-testid="plan-chart-field" data-key={key} readonly data-tip={t('codex.fieldInFile')} value={shown.text} />
            {/if}
          {/each}
        </div>
      {:else}
        <p class="nofields">{t('plan.noFields')}</p>
      {/if}
    </section>
  {/each}
</div>

<style>
  .charts {
    display: flex;
    flex-direction: column;
    gap: 26px;
  }
  .who {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 6px;
  }
  .name {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 19px;
    color: var(--ink);
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .tool {
    margin-left: auto;
    padding: 2px 8px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
  }
  .tool:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .tool:focus-visible,
  .go:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(96px, max-content) minmax(0, 1fr);
    align-items: baseline;
    gap: 2px 16px;
    margin-left: 26px;
  }
  .lab {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .grid :global(.pf.cf),
  .ro {
    font-size: 15px;
    color: var(--ink);
  }
  .ro {
    padding: 4px 8px;
    border: 1px dashed var(--line-soft);
    border-radius: 5px;
    background: transparent;
    color: var(--ink-2);
    font: inherit;
    font-size: 14px;
    outline: none;
  }
  .nofields {
    margin: 0 0 0 26px;
    font-size: 13px;
    color: var(--ink-3);
  }
  .empty p {
    margin: 0 0 8px;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  .go {
    padding: 3px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
  }
  .go:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
</style>
