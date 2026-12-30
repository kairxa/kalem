<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { isImeKey } from '../../editor/ime';
  import type { CraftLensId } from '../../editor/extensions/lens';
  import { getLocale, t } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { craftLenses } from '../../stores/craftLenses.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { EN_STARTER_WORDS, ID_STARTER_WORDS } from '../../writing/craftLensesData';
  import Icon from '../ui/Icon.svelte';

  let { onclose }: { onclose: () => void } = $props();

  let panelEl = $state<HTMLElement | null>(null);
  let draftWord = $state('');
  const uid = $props.id();
  const starters = $derived(getLocale() === 'id' ? ID_STARTER_WORDS : EN_STARTER_WORDS);
  let selectedPhrase = $state('');
  const existingKeys = $derived(new Set(craftLenses.words.map((w) => w.toLowerCase())));

  onMount(() => {
    selectedPhrase = craftLenses.selectedEditorPhrase();
    if (!craftLenses.loaded) void craftLenses.loadStyle();
    void tick().then(() => {
      panelEl?.focus({ preventScroll: true });
    });
  });

  function choose(id: CraftLensId | null): void {
    if (id === null) {
      craftLenses.clear();
      onclose();
      editorSession.focus();
      return;
    }
    craftLenses.setLens(id);
  }

  function submitWord(): void {
    const trimmed = draftWord.trim();
    if (!trimmed || !craftLenses.loaded) return;
    if (existingKeys.has(trimmed.toLowerCase())) {
      draftWord = '';
      return;
    }
    const added = craftLenses.addWord(trimmed);
    if (added) {
      draftWord = '';
      if (craftLenses.active !== 'words') craftLenses.setLens('words');
    }
  }

  function onInputKey(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      submitWord();
    }
  }

  function onKeydown(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      editorSession.focus();
    }
  }

  function onOutsidePointer(e: PointerEvent): void {
    if (mobile.isCompact || !panelEl) return;
    const target = e.target as Node | null;
    if (target && panelEl.contains(target)) return;
    if (target instanceof Element && target.closest('[data-testid="focus-lens-btn"], [data-testid="mobile-focus-lens"], [data-testid="mobile-lens-open"], [data-testid="active-lens-chip"]')) {
      return;
    }
    onclose();
  }
</script>

<svelte:window onpointerdown={onOutsidePointer} />

{#if mobile.isCompact}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="lens-backdrop" onclick={onclose}></div>
{/if}

<div
  bind:this={panelEl}
  class="lens-pop"
  class:sheet={mobile.isCompact}
  class:in-focus={ui.focus && !mobile.isCompact}
  role="dialog"
  aria-modal={mobile.isCompact ? 'true' : undefined}
  aria-labelledby="{uid}-title"
  tabindex="-1"
  data-testid="lens-popover"
  onkeydown={onKeydown}
>
  <header class="lens-head">
    <h2 id="{uid}-title" class="lens-title">{t('lenses.title')}</h2>
    <div class="lens-head-actions">
      {#if craftLenses.active}
        <button
          type="button"
          class="lens-off"
          data-testid="lens-turn-off"
          onclick={() => choose(null)}
        >
          {t('lenses.off')}
        </button>
      {/if}
      <button
        type="button"
        class="lens-close"
        aria-label={t('lenses.close')}
        data-testid="lens-popover-close"
        onclick={() => {
          onclose();
          editorSession.focus();
        }}
      >
        <Icon name="close" size={14} />
      </button>
    </div>
  </header>

  <p class="lens-lead">{t('lenses.lead')}</p>

  <div class="lens-list" role="group" aria-label={t('lenses.title')}>
    <div class="lens-row">
      <button
        type="button"
        class="lens-opt"
        class:active={craftLenses.active === 'dialogue'}
        aria-pressed={craftLenses.active === 'dialogue'}
        data-testid="lens-opt-dialogue"
        onclick={() => choose(craftLenses.active === 'dialogue' ? null : 'dialogue')}
      >
        <span class="lens-name">{t('lenses.dialogue')}</span>
        <span class="lens-desc">{t('lenses.dialogueDesc')}</span>
      </button>
      {#if craftLenses.active === 'dialogue'}
        <button
          type="button"
          class="lens-flip"
          class:active={craftLenses.dialogueInvert}
          aria-pressed={craftLenses.dialogueInvert}
          data-testid="lens-dialogue-flip"
          onclick={() => craftLenses.toggleDialogueInvert()}
        >
          {craftLenses.dialogueInvert ? t('lenses.narrationOnly') : t('lenses.flipToNarration')}
        </button>
      {/if}
    </div>
    {#if craftLenses.active === 'dialogue' && craftLenses.noDialogueHere}
      <p class="lens-note" data-testid="lens-no-dialogue">{t('lenses.noDialogue')}</p>
    {/if}

    <button
      type="button"
      class="lens-opt"
      class:active={craftLenses.active === 'repeats'}
      aria-pressed={craftLenses.active === 'repeats'}
      data-testid="lens-opt-repeats"
      onclick={() => choose(craftLenses.active === 'repeats' ? null : 'repeats')}
    >
      <span class="lens-name">{t('lenses.repeats')}</span>
      <span class="lens-desc">{t('lenses.repeatsDesc')}</span>
    </button>

    <button
      type="button"
      class="lens-opt"
      class:active={craftLenses.active === 'words'}
      aria-pressed={craftLenses.active === 'words'}
      data-testid="lens-opt-words"
      onclick={() => choose(craftLenses.active === 'words' ? null : 'words')}
    >
      <span class="lens-name">{t('lenses.words')}</span>
      <span class="lens-desc">{t('lenses.wordsDesc')}</span>
    </button>
  </div>

  {#if craftLenses.active === 'words'}
    <div class="words-box" data-testid="lens-words-editor">
      {#if craftLenses.status === 'invalid'}
        <div class="lens-conflict" role="alert" data-testid="lens-words-invalid">
          <span>{t('lenses.styleInvalid')}</span>
          <button
            type="button"
            class="lens-reload"
            data-testid="lens-words-reload"
            onclick={() => void craftLenses.reloadStyle()}
          >
            {t('lenses.reload')}
          </button>
        </div>
      {:else}
        {#if craftLenses.conflict}
          <div class="lens-conflict" role="status" data-testid="lens-words-conflict">
            <span>{t('lenses.styleConflict')}</span>
            <button
              type="button"
              class="lens-reload"
              data-testid="lens-words-reload"
              onclick={() => void craftLenses.reloadStyle()}
            >
              {t('lenses.reload')}
            </button>
          </div>
        {:else if craftLenses.saveFailed}
          <div class="lens-conflict" role="alert" data-testid="lens-words-failed">
            <span>{t('lenses.saveFailedBanner')}</span>
            <div class="lens-conflict-acts">
              <button
                type="button"
                class="lens-reload"
                data-testid="lens-words-retry"
                onclick={() => void craftLenses.flushPending()}
              >
                {t('lenses.retry')}
              </button>
              <button
                type="button"
                class="lens-reload"
                data-testid="lens-words-reload"
                onclick={() => void craftLenses.reloadStyle()}
              >
                {t('lenses.reload')}
              </button>
            </div>
          </div>
        {/if}

        <div class="words-add">
          <input
            type="text"
            class="words-input"
            maxlength="80"
            disabled={!craftLenses.loaded}
            placeholder={t('lenses.addPlaceholder')}
            aria-label={t('lenses.addPlaceholder')}
            bind:value={draftWord}
            onkeydown={onInputKey}
            data-testid="lens-word-input"
          />
          <button
            type="button"
            class="words-submit"
            disabled={!craftLenses.loaded || !draftWord.trim()}
            onclick={submitWord}
            data-testid="lens-word-add"
          >
            {t('lenses.add')}
          </button>
        </div>

        {#if craftLenses.loaded && selectedPhrase && !existingKeys.has(selectedPhrase.toLowerCase())}
          <button
            type="button"
            class="words-sel"
            data-testid="lens-add-selection"
            onclick={() => craftLenses.addSelection()}
          >
            {t('lenses.addSelection', { text: selectedPhrase })}
          </button>
        {/if}

        {#if craftLenses.words.length > 0}
          <div class="chip-list" data-testid="lens-word-chips">
            {#each craftLenses.words as w (w)}
              <span class="word-chip">
                <span>{w}</span>
                <button
                  type="button"
                  class="chip-rm"
                  aria-label={t('lenses.removeWord', { word: w })}
                  data-testid="lens-word-remove"
                  onclick={() => craftLenses.removeWord(w)}
                >
                  ×
                </button>
              </span>
            {/each}
          </div>
        {:else}
          <p class="lens-note">{t('lenses.wordsEmpty')}</p>
        {/if}

        <div class="starters">
          <span class="starters-label">{t('lenses.starters')}</span>
          <div class="chip-list">
            {#each starters as s (s)}
              {#if !existingKeys.has(s.toLowerCase())}
                <button
                  type="button"
                  class="starter-chip"
                  disabled={!craftLenses.loaded}
                  data-testid="lens-starter-chip"
                  onclick={() => craftLenses.addWord(s)}
                >
                  + {s}
                </button>
              {/if}
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .lens-backdrop {
    position: fixed;
    inset: 0;
    z-index: 44;
    background: color-mix(in oklch, var(--ink) 28%, transparent);
  }
  .lens-pop {
    position: absolute;
    top: 16px;
    right: 22px;
    z-index: 45;
    width: min(340px, calc(100% - 32px));
    max-height: calc(100% - 48px);
    overflow-y: auto;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    padding: 14px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    outline: none;
  }
  .lens-pop.in-focus {
    top: 62px;
  }
  .lens-pop.sheet {
    position: fixed;
    top: auto;
    left: 0;
    right: 0;
    bottom: var(--kb, 0px);
    width: auto;
    max-height: min(78dvh, calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - 24px));
    border-radius: 16px 16px 0 0;
    border-left: 0;
    border-right: 0;
    border-bottom: 0;
    padding: 16px calc(16px + var(--safe-right, 0px)) calc(18px + var(--safe-bottom-eff, 0px)) calc(16px + var(--safe-left, 0px));
  }
  .lens-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 4px;
  }
  .lens-title {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
    color: var(--ink);
  }
  .lens-head-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .lens-off {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    padding: 4px 8px;
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .lens-off:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .lens-close {
    width: 28px;
    height: 28px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
  }
  .lens-close:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .lens-lead {
    margin: 0 0 10px;
    font-size: 12px;
    color: var(--ink-3);
    line-height: 1.45;
  }
  .lens-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lens-row {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .lens-opt {
    width: 100%;
    text-align: left;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink);
    padding: 9px 11px;
    border-radius: var(--radius-btn);
    cursor: pointer;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .lens-opt:hover {
    background: var(--bg-raise);
    border-color: var(--line);
  }
  .lens-opt.active {
    background: var(--bg-raise);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .lens-name {
    font-size: 13px;
    font-weight: 500;
  }
  .lens-desc {
    font-size: 11.5px;
    color: var(--ink-3);
  }
  .lens-flip {
    align-self: flex-start;
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    padding: 5px 10px;
    border-radius: 6px;
    cursor: pointer;
  }
  .lens-flip.active,
  .lens-flip:hover {
    color: var(--ink);
    background: var(--bg-raise);
    border-color: var(--line);
  }
  .lens-note {
    margin: 4px 0 2px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .words-box {
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .lens-conflict {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-2);
    background: var(--bg-raise);
    padding: 6px 8px;
    border-radius: 6px;
  }
  .lens-conflict-acts {
    display: inline-flex;
    gap: 6px;
    flex: none;
  }
  .lens-reload {
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font-size: 11.5px;
    padding: 3px 8px;
    border-radius: 4px;
    cursor: pointer;
  }
  .words-add {
    display: flex;
    gap: 6px;
  }
  .words-input {
    flex: 1;
    min-width: 0;
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
    padding: 6px 9px;
    border-radius: 6px;
  }
  .words-submit {
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    font-size: 12.5px;
    padding: 6px 11px;
    border-radius: 6px;
    cursor: pointer;
  }
  .words-submit:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .words-sel {
    align-self: flex-start;
    border: 1px dashed var(--line);
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    padding: 5px 9px;
    border-radius: 6px;
    cursor: pointer;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .words-sel:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .chip-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .word-chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    color: var(--ink);
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 999px;
    padding: 3px 6px 3px 10px;
  }
  .chip-rm {
    border: 0;
    background: transparent;
    color: var(--ink-3);
    cursor: pointer;
    font-size: 14px;
    line-height: 1;
    padding: 2px 4px;
    border-radius: 999px;
  }
  .chip-rm:hover {
    color: var(--ink);
  }
  .starters {
    display: flex;
    flex-direction: column;
    gap: 5px;
    margin-top: 2px;
  }
  .starters-label {
    font-size: 11px;
    color: var(--ink-3);
  }
  .starter-chip {
    border: 1px solid var(--line);
    background: transparent;
    color: var(--ink-2);
    font-size: 11.5px;
    padding: 3px 8px;
    border-radius: 999px;
    cursor: pointer;
  }
  .starter-chip:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .lens-pop.sheet .lens-opt,
  .lens-pop.sheet .lens-flip,
  .lens-pop.sheet .lens-off,
  .lens-pop.sheet .lens-close,
  .lens-pop.sheet .words-input,
  .lens-pop.sheet .words-submit,
  .lens-pop.sheet .words-sel,
  .lens-pop.sheet .lens-reload,
  .lens-pop.sheet .starter-chip {
    min-height: 44px;
  }
  .lens-pop.sheet .lens-close,
  .lens-pop.sheet .chip-rm {
    min-width: 44px;
    min-height: 44px;
  }
</style>
