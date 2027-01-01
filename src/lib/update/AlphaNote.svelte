<script lang="ts">
  import { t } from '../i18n';
  import { update } from './update.svelte';

  const s = $derived(update.status);
  const show = $derived(!!s && !s.settings.note_seen && (update.alpha || s.state !== 'disabled'));
</script>

{#if show && s}
  <div class="note" role="note" aria-labelledby="alpha-note-title" data-testid="alpha-note">
    <h2 class="label-caps" id="alpha-note-title" data-testid="alpha-note-title">{t(update.alpha ? 'alpha.noteTitle' : 'update.noteTitle')}</h2>
    <p data-testid="alpha-note-body">{t(update.alpha ? 'alpha.noteBody' : 'update.noteBody')}</p>
    <div class="row">
      {#if s.state !== 'disabled'}
        <label class="choice">
          <input type="checkbox" data-testid="alpha-note-auto" checked={s.settings.auto} onchange={(e) => void update.setAuto(e.currentTarget.checked)} />
          {t('alpha.noteAuto')}
        </label>
      {/if}
      <button type="button" class="ok" data-testid="alpha-note-ok" onclick={() => void update.markNoteSeen()}>{t('alpha.noteOk')}</button>
    </div>
  </div>
{/if}

<style>
  .note {
    margin: 0 0 30px;
  }
  h2 {
    margin: 0 0 6px;
    font-weight: 400;
  }
  p {
    margin: 0 0 10px;
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .choice input {
    margin: 0;
    width: 13px;
    height: 13px;
    accent-color: var(--akari);
  }
  .ok {
    flex: none;
    margin-left: auto;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .ok:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
</style>
