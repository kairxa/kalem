<script lang="ts">
  import { t } from '../../i18n';
  import { update } from '../../update/update.svelte';
  import { progressPct, statusLine } from '../../update/line';
  import Icon from '../ui/Icon.svelte';

  const uid = $props.id();
  const s = $derived(update.status);
  const state = $derived(s?.state ?? 'disabled');
  const line = $derived(s ? statusLine(s) : t('update.status.disabled'));
  const pct = $derived(progressPct(s));
</script>

<section class="group" aria-labelledby="{uid}-updates" data-testid="settings-updates">
  <h3 class="label-caps" id="{uid}-updates">{t('update.section')}</h3>
  {#if state !== 'disabled' && s}
    <label class="choice check">
      <input type="checkbox" data-testid="update-auto" checked={s.settings.auto} onchange={(e) => void update.setAuto(e.currentTarget.checked)} />
      {t('update.auto')}
    </label>
    <p class="hint">{t('update.autoHint')}</p>
  {/if}
  <div class="row">
    <p class="state" data-testid="update-status" data-state={state} data-failure={s?.failure ?? undefined} role="status">{line}</p>
    {#if state !== 'disabled' && state !== 'ready' && state !== 'installing'}
      <button type="button" class="quiet" data-testid="update-check" disabled={state === 'checking' || state === 'downloading'} onclick={() => void update.check(true)}>{t('update.check')}</button>
    {/if}
  </div>
  {#if state === 'downloading' && s?.progress}
    <div class="bar" role="progressbar" aria-label={t('update.status.downloading', { version: s.offer?.version ?? '' })} aria-valuemin="0" aria-valuemax={100} aria-valuenow={pct} data-testid="update-progress">
      <span style:width="{pct}%"></span>
    </div>
  {/if}
  {#if state === 'ready' && s?.offer}
    {#if s.offer.notes}
      <details class="notes" data-testid="update-notes">
        <summary>
          <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
          <span>{t('update.notes', { version: s.offer.version })}</span>
        </summary>
        <p>{s.offer.notes}</p>
      </details>
    {/if}
    <button type="button" class="btn-action restart" data-testid="update-restart" disabled={update.restarting} onclick={() => void update.restart()}>{t('update.restart')}</button>
    <p class="hint">{t('update.restartHint')}</p>
  {/if}
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h3 {
    margin: 0 0 14px;
    font-weight: 400;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 0;
    color: var(--ink);
    cursor: pointer;
  }
  .choice.check {
    margin: 4px 0 6px;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--ink-2);
    cursor: inherit;
  }
  .hint {
    margin: 0 0 12px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    margin: 0 0 10px;
  }
  .state {
    margin: 0;
    font-size: 13px;
    color: var(--ink-2);
  }
  .state[data-state='ready'] {
    color: var(--ink);
  }
  .quiet {
    flex: none;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .quiet:hover:not(:disabled) {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet:disabled {
    opacity: 0.5;
  }
  .btn-action.restart {
    margin: 4px 0 8px;
    padding: 5px 12px;
    font-size: 13px;
  }
  .btn-action.restart:disabled {
    opacity: 0.5;
  }
  .bar {
    height: 2px;
    margin: 0 0 12px;
    background: var(--line-soft);
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--akari);
    transition: width 0.2s var(--ease);
  }
  .notes {
    margin: 0 0 10px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .notes summary {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    list-style: none;
  }
  .notes summary::-webkit-details-marker {
    display: none;
  }
  .notes .chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    transition: transform 0.16s var(--ease);
  }
  .notes[open] > summary .chev {
    transform: rotate(90deg);
  }
  .notes p {
    margin: 8px 0 0 18px;
    white-space: pre-wrap;
    font-family: var(--serif);
    font-size: 14px;
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .bar span,
    .notes .chev {
      transition: none;
    }
  }
</style>
