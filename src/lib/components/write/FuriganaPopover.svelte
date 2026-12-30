<script module lang="ts">
  export const FURIGANA_POPOVER_MARKER = 'kalem-furigana-popover-v1';
</script>

<script lang="ts">
  import { EditorSelection } from '@codemirror/state';
  import { tick } from 'svelte';
  import { isValidFuriganaPart, MAX_BASE_CHARS, MAX_READING_CHARS } from '../../editor/dialect/furigana';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { focusDialog, sheetKeys } from '../ui/sheet';
  import { furiganaPopover, type FuriganaEditTarget } from '../../stores/furiganaPopover.svelte';

  let { target }: { target: FuriganaEditTarget } = $props();

  let base = $state('');
  let reading = $state('');
  let error = $state<string | null>(null);
  let dialogEl = $state<HTMLElement | null>(null);
  let baseInput: HTMLInputElement | undefined = $state();
  let readingInput: HTMLInputElement | undefined = $state();

  $effect(() => {
    base = target.base;
    reading = target.reading;
    error = null;
    void tick().then(() => {
      const el = target.focusField === 'reading' ? readingInput : baseInput;
      el?.focus();
      el?.select();
    });
  });

  function validate(): string | null {
    if (!isValidFuriganaPart(base, MAX_BASE_CHARS)) return t('furigana.invalidBase');
    if (!isValidFuriganaPart(reading, MAX_READING_CHARS)) return t('furigana.invalidReading');
    return null;
  }

  function apply(): void {
    const err = validate();
    if (err) {
      error = err;
      return;
    }
    const { view, from, to } = target;
    if (view.state.readOnly || from < 0 || to > view.state.doc.length || from > to) {
      furiganaPopover.close(true);
      return;
    }
    const insert = `{${base}|${reading}}`;
    view.dispatch({
      changes: { from, to, insert },
      selection: EditorSelection.cursor(from + insert.length),
      userEvent: 'input.furigana',
    });
    furiganaPopover.close(true);
  }

  function removeReading(): void {
    const { view, from, to } = target;
    if (view.state.readOnly || from < 0 || to > view.state.doc.length || from > to) {
      furiganaPopover.close(true);
      return;
    }
    const candidate = base.trim();
    const keep = isValidFuriganaPart(candidate, MAX_BASE_CHARS) ? candidate : target.base;
    view.dispatch({
      changes: { from, to, insert: keep },
      selection: EditorSelection.cursor(from + keep.length),
      userEvent: 'delete.furigana',
    });
    furiganaPopover.close(true);
  }

  function onInputKey(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      apply();
    }
  }
</script>

<div
  class="backdrop"
  role="presentation"
  onpointerdown={(e) => {
    if (e.target === e.currentTarget) furiganaPopover.close(true);
  }}
>
  <div
    bind:this={dialogEl}
    class="dialog"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label={t('furigana.dialogTitle')}
    data-testid="furigana-popover"
    data-lazy-marker={FURIGANA_POPOVER_MARKER}
    {@attach focusDialog}
    onkeydown={(e) => sheetKeys(e, dialogEl, () => furiganaPopover.close(true))}
  >
    <h2 class="title">{t('furigana.dialogTitle')}</h2>
    <div class="fields">
      <label class="field">
        <span>{t('furigana.baseLabel')}</span>
        <input
          bind:this={baseInput}
          type="text"
          bind:value={base}
          placeholder={t('furigana.basePlaceholder')}
          data-testid="furigana-base-input"
          onkeydown={onInputKey}
        />
      </label>
      <label class="field">
        <span>{t('furigana.readingLabel')}</span>
        <input
          bind:this={readingInput}
          type="text"
          bind:value={reading}
          placeholder={t('furigana.readingPlaceholder')}
          data-testid="furigana-reading-input"
          onkeydown={onInputKey}
        />
      </label>
    </div>
    {#if base.trim() && reading.trim()}
      <div class="preview" aria-label={t('furigana.previewLabel')}>
        <ruby>{base}<rp>(</rp><rt>{reading}</rt><rp>)</rp></ruby>
      </div>
    {/if}
    {#if error}
      <p class="err" role="alert">{error}</p>
    {/if}
    <div class="actions">
      {#if target.editing}
        <button type="button" class="btn-danger" data-testid="furigana-remove" onclick={removeReading}>
          {t('furigana.remove')}
        </button>
      {/if}
      <div class="spacer"></div>
      <button type="button" class="btn-ghost" onclick={() => furiganaPopover.close(true)}>
        {t('common.cancel')}
      </button>
      <button type="button" class="btn-primary" data-testid="furigana-apply" onclick={apply}>
        {target.editing ? t('common.save') : t('furigana.insert')}
      </button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 620;
    background: color-mix(in oklch, var(--bg) 52%, transparent);
    display: grid;
    place-items: center;
    padding: 16px;
  }
  .dialog {
    width: min(380px, 100%);
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 18px;
    box-shadow: 0 12px 32px color-mix(in oklch, var(--shadow) 38%, transparent);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .title {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
    color: var(--ink);
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .field input {
    min-height: 44px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font-size: 14px;
  }
  .preview {
    padding: 10px;
    border-radius: 6px;
    background: var(--bg);
    text-align: center;
    font-family: var(--prose-font);
    font-size: 18px;
    color: var(--ink);
  }
  .preview rt {
    font-size: 0.55em;
    color: var(--ink-2);
  }
  .err {
    margin: 0;
    font-size: 12px;
    color: var(--shu);
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .spacer {
    flex: 1;
  }
  .actions button {
    min-height: 44px;
    padding: 0 14px;
    border-radius: 6px;
    font-size: 13px;
    cursor: pointer;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink);
  }
  .btn-primary {
    background: var(--akari);
    color: var(--bg);
    border-color: transparent;
  }
  .btn-danger {
    color: var(--shu);
  }
</style>
