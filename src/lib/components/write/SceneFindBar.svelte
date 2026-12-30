<script lang="ts">
  import { tick } from 'svelte';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { sceneFind } from '../../stores/sceneFind.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';

  let findInput = $state<HTMLInputElement | null>(null);
  let replaceInput = $state<HTMLInputElement | null>(null);

  const countText = $derived.by(() => {
    if (!sceneFind.query) return '';
    const total = sceneFind.matches.length;
    if (!total) return t('sceneFind.none');
    return t('sceneFind.count', {
      current: formatNumber(Math.max(1, sceneFind.activeIndex + 1)),
      total: formatNumber(total),
    });
  });

  $effect(() => {
    void sceneFind.focusSeq;
    if (!sceneFind.open) return;
    void tick().then(() => {
      findInput?.focus();
      findInput?.select();
    });
  });

  function onFindKey(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      sceneFind.close(true);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      sceneFind.step(e.shiftKey ? -1 : 1);
    }
  }

  function onReplaceKey(e: KeyboardEvent): void {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      sceneFind.close(true);
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      if (e.ctrlKey || e.metaKey) void sceneFind.replaceAll();
      else void sceneFind.replaceCurrent();
    }
  }

  function toggleReplaceRow(): void {
    sceneFind.toggleReplace();
    if (sceneFind.showReplace) void tick().then(() => replaceInput?.focus());
  }
</script>

<div
  class="sfind"
  class:focus-offset={ui.focus}
  role="search"
  aria-label={t('sceneFind.label')}
  data-testid="scene-find-bar"
>
  <div class="row find-row">
    <button
      type="button"
      class="ico expand"
      class:on={sceneFind.showReplace}
      data-testid="scene-find-toggle-replace"
      aria-label={t('sceneFind.toggleReplace')}
      aria-expanded={sceneFind.showReplace}
      aria-controls="scene-find-replace-row"
      onclick={toggleReplaceRow}
    >
      <Icon name="chev" size={12} />
    </button>
    <input
      bind:this={findInput}
      type="search"
      class="inp"
      data-testid="scene-find-input"
      placeholder={t('sceneFind.placeholder')}
      aria-label={t('sceneFind.placeholder')}
      value={sceneFind.query}
      oninput={(e) => sceneFind.setQuery(e.currentTarget.value)}
      onkeydown={onFindKey}
      spellcheck="false"
    />
    <span class="status" role="status" aria-live="polite" aria-atomic="true" data-testid="scene-find-count">{countText}</span>
    <button
      type="button"
      class="opt"
      class:on={sceneFind.matchCase}
      data-testid="scene-find-case"
      aria-pressed={sceneFind.matchCase}
      aria-label={t('search.case')}
      title={t('search.case')}
      onclick={() => sceneFind.toggleCase()}
    >
      <span class="glyph" aria-hidden="true" data-glyph={t('search.caseGlyph')}></span>
    </button>
    <button
      type="button"
      class="opt"
      class:on={sceneFind.wholeWord}
      data-testid="scene-find-word"
      aria-pressed={sceneFind.wholeWord}
      aria-label={t('search.word')}
      title={t('search.word')}
      onclick={() => sceneFind.toggleWholeWord()}
    >
      <span class="glyph" aria-hidden="true" data-glyph={t('search.wordGlyph')}></span>
    </button>
    <button
      type="button"
      class="ico nav"
      data-testid="scene-find-prev"
      aria-label={t('sceneFind.prev')}
      disabled={!sceneFind.matches.length}
      onclick={() => sceneFind.step(-1)}
    >
      <Icon name="chev" size={12} class="up" />
    </button>
    <button
      type="button"
      class="ico nav"
      data-testid="scene-find-next"
      aria-label={t('sceneFind.next')}
      disabled={!sceneFind.matches.length}
      onclick={() => sceneFind.step(1)}
    >
      <Icon name="chev" size={12} class="down" />
    </button>
    <button
      type="button"
      class="ico close-btn"
      data-testid="scene-find-close"
      aria-label={t('sceneFind.close')}
      onclick={() => sceneFind.close(true)}
    >
      <Icon name="close" size={13} />
    </button>
  </div>

  {#if sceneFind.showReplace}
    <div id="scene-find-replace-row" class="row repl-row" data-testid="scene-find-replace-row">
      <span class="spacer" aria-hidden="true"></span>
      <input
        bind:this={replaceInput}
        type="text"
        class="inp"
        data-testid="scene-find-replace-input"
        placeholder={t('sceneFind.replacePlaceholder')}
        aria-label={t('sceneFind.replacePlaceholder')}
        value={sceneFind.replacement}
        oninput={(e) => sceneFind.setReplacement(e.currentTarget.value)}
        onkeydown={onReplaceKey}
        spellcheck="false"
      />
      <button
        type="button"
        class="act"
        data-testid="scene-find-replace-one"
        disabled={!sceneFind.matches.length}
        onclick={() => void sceneFind.replaceCurrent()}
      >{t('sceneFind.replaceOne')}</button>
      <button
        type="button"
        class="act"
        data-testid="scene-find-replace-all"
        disabled={!sceneFind.matches.length}
        onclick={() => void sceneFind.replaceAll()}
      >{t('sceneFind.replaceAll')}</button>
    </div>
  {/if}
</div>

<style>
  .sfind {
    position: absolute;
    top: 6px;
    right: 20px;
    z-index: 24;
    width: min(400px, calc(100% - 32px));
    padding: 6px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .sfind.focus-offset {
    top: 56px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .spacer {
    width: 24px;
    flex: none;
  }
  .inp {
    flex: 1 1 120px;
    min-width: 0;
    padding: 4px 8px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
    background: var(--bg);
    color: var(--ink);
    font-size: 13px;
    font-family: inherit;
  }
  .inp:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .status {
    flex: none;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    padding: 0 4px;
    white-space: nowrap;
  }
  .ico,
  .opt,
  .act {
    flex: none;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 26px;
    min-width: 26px;
    padding: 0 6px;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    font-size: 12px;
    color: var(--ink-2);
    background: transparent;
  }
  .ico:hover:not(:disabled),
  .opt:hover,
  .act:hover:not(:disabled) {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .opt.on {
    border-color: var(--line);
    background: var(--bg);
    color: var(--akari);
  }
  .glyph::before {
    content: attr(data-glyph);
  }
  .act {
    border-color: var(--line);
    padding: 0 9px;
  }
  .ico:disabled,
  .act:disabled {
    opacity: 0.42;
    cursor: default;
  }
  .ico:focus-visible,
  .opt:focus-visible,
  .act:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .expand.on :global(svg) {
    transform: rotate(90deg);
  }
  .ico :global(.up) {
    transform: rotate(-90deg);
  }
  .ico :global(.down) {
    transform: rotate(90deg);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .sfind {
    top: calc(12px + var(--safe-top, 0px));
    left: 12px;
    right: 12px;
    width: auto;
    border-radius: var(--radius-sheet, 8px);
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .sfind.focus-offset {
    top: calc(12px + var(--safe-top, 0px));
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row,
  :global(:is([data-platform='android'], [data-platform='ios'])) .repl-row {
    flex-wrap: wrap;
    row-gap: 6px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row .inp {
    order: 1;
    flex: 1 1 calc(100% - 52px);
    min-height: 44px;
    font-size: 15px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row .close-btn {
    order: 2;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row .expand {
    order: 3;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row .opt {
    order: 4;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row .nav {
    order: 5;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .find-row .status {
    order: 6;
    margin-left: auto;
    font-size: 12px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .repl-row .spacer {
    display: none;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .repl-row .inp {
    flex: 1 1 100%;
    min-height: 44px;
    font-size: 15px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .ico,
  :global(:is([data-platform='android'], [data-platform='ios'])) .opt,
  :global(:is([data-platform='android'], [data-platform='ios'])) .act {
    min-height: 44px;
    min-width: 44px;
  }
  @media (max-width: 520px) {
    .sfind {
      left: 12px;
      right: 12px;
      width: auto;
    }
    .find-row,
    .repl-row {
      flex-wrap: wrap;
      row-gap: 6px;
    }
    .find-row .inp {
      order: 1;
      flex: 1 1 calc(100% - 48px);
    }
    .find-row .close-btn {
      order: 2;
    }
    .find-row .expand {
      order: 3;
    }
    .find-row .opt {
      order: 4;
    }
    .find-row .nav {
      order: 5;
    }
    .find-row .status {
      order: 6;
      margin-left: auto;
    }
    .repl-row .spacer {
      display: none;
    }
    .repl-row .inp {
      flex: 1 1 100%;
    }
  }
</style>
