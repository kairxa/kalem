<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { copyPlainText, copyRichHtml } from '../../compile/clipboard';
  import { t, type MessageKey } from '../../i18n';
  import { ipc, type WebBreakStyle, type WebCopyResult, type WebCopyScope } from '../../ipc';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  let {
    open,
    scope,
    onclose,
  }: {
    open: boolean;
    scope: WebCopyScope | null;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  let dialog = $state<HTMLElement | null>(null);
  let mode = $state<'rich' | 'html' | 'markdown'>('rich');
  let includeTitle = $state(false);
  let includeAuthorNotes = $state(false);
  let breakStyle = $state<WebBreakStyle>('stars');
  let loading = $state(false);
  let error = $state<string | null>(null);
  let result = $state.raw<WebCopyResult | null>(null);
  let seq = 0;
  let lastSession = -1;

  $effect(() => {
    const sess = project.session;
    if (sess !== lastSession) {
      lastSession = sess;
      untrack(() => {
        includeAuthorNotes = false;
        includeTitle = false;
      });
    }
  });

  const BREAKS: [WebBreakStyle, MessageKey][] = [
    ['stars', 'webCopy.breakStars'],
    ['asterism', 'webCopy.breakAsterism'],
    ['rule', 'webCopy.breakRule'],
  ];

  const MODES: readonly ('rich' | 'html' | 'markdown')[] = ['rich', 'html', 'markdown'];

  function stripCmdPrefix(e: unknown): string {
    const msg = e instanceof Error ? e.message : String(e);
    return msg.replace(/^[a-z0-9_]+:\s*/i, '');
  }

  $effect(() => {
    if (!open || !scope) {
      seq += 1;
      result = null;
      error = null;
      loading = false;
      return;
    }
    const curScope = scope;
    const reqTitle = includeTitle;
    const reqNotes = includeAuthorNotes;
    const reqBreak = breakStyle;
    const originSession = project.session;
    const mySeq = ++seq;
    loading = true;
    error = null;
    void (async () => {
      try {
        const flushed = await editorSession.flushAll();
        if (mySeq !== seq || project.session !== originSession) return;
        if (!flushed) {
          error = t('webCopy.saveFirst');
          return;
        }
        const res = await ipc.webCopyRender({
          scope: curScope,
          include_title: reqTitle,
          include_author_notes: reqNotes,
          break_style: reqBreak,
        });
        if (mySeq !== seq || project.session !== originSession) return;
        result = res;
      } catch (e) {
        if (mySeq !== seq || project.session !== originSession) return;
        error = stripCmdPrefix(e);
      } finally {
        if (mySeq === seq) loading = false;
      }
    })();
  });

  onDestroy(() => {
    seq += 1;
  });

  $effect(() => {
    if (!open || !dialog) return;
    untrack(() => (sheetTabbables(dialog)[0] ?? dialog)?.focus());
  });

  function onTabKey(e: KeyboardEvent) {
    const idx = MODES.indexOf(mode);
    let next: (typeof MODES)[number] | null = null;
    if (e.key === 'ArrowRight') next = MODES[(idx + 1) % MODES.length];
    else if (e.key === 'ArrowLeft') next = MODES[(idx - 1 + MODES.length) % MODES.length];
    if (!next) return;
    e.preventDefault();
    mode = next;
    const id = next === 'rich' ? `${uid}-tab-rich` : next === 'html' ? `${uid}-tab-html` : `${uid}-tab-md`;
    document.getElementById(id)?.focus();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key === 'Tab') trapSheetTab(e, dialog, sheetTabbables(dialog));
  }

  async function copyMain() {
    if (!result) return;
    if (mode === 'rich') {
      const outcome = await copyRichHtml(result.html, result.plain);
      if (outcome === 'rich') ui.toast(t('webCopy.copiedRich'), 'info');
      else if (outcome === 'plain_fallback') ui.toast(t('webCopy.copiedPlainFallback'), 'warn');
      else ui.toast(t('webCopy.copyFailed'), 'error');
    } else if (mode === 'html') {
      const ok = await copyPlainText(result.html);
      ui.toast(ok ? t('webCopy.copiedHtml') : t('webCopy.copyFailed'), ok ? 'info' : 'error');
    } else {
      const ok = await copyPlainText(result.markdown);
      ui.toast(ok ? t('webCopy.copiedMarkdown') : t('webCopy.copyFailed'), ok ? 'info' : 'error');
    }
  }

  async function copyTitle() {
    if (!result?.title) return;
    const ok = await copyPlainText(result.title);
    ui.toast(ok ? t('webCopy.copiedTitle') : t('webCopy.copyFailed'), ok ? 'info' : 'error');
  }

  async function copyNote(which: 'before' | 'after') {
    if (!result) return;
    const html = which === 'before' ? result.note_before_html : result.note_after_html;
    const md = which === 'before' ? result.note_before_md : result.note_after_md;
    const plain = which === 'before' ? result.note_before_plain : result.note_after_plain;
    if (!html || !md || !plain) return;
    if (mode === 'rich') {
      const outcome = await copyRichHtml(html, plain);
      if (outcome === 'rich') ui.toast(t('webCopy.copiedNote'), 'info');
      else if (outcome === 'plain_fallback') ui.toast(t('webCopy.copiedPlainFallback'), 'warn');
      else ui.toast(t('webCopy.copyFailed'), 'error');
    } else {
      const ok = await copyPlainText(mode === 'html' ? html : md);
      ui.toast(ok ? t('webCopy.copiedNote') : t('webCopy.copyFailed'), ok ? 'info' : 'error');
    }
  }
</script>

{#if open}
  <div class="scrim" role="presentation" onclick={onclose}></div>
  <div
    class="modal"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-chrome="sheet"
    data-testid="web-copy-modal"
    bind:this={dialog}
    {onkeydown}
  >
    <header class="head">
      <div>
        <h2 id="{uid}-title">{t('webCopy.title')}</h2>
        {#if result}
          <p class="sub" data-testid="web-copy-stats">
            {result.title ? `${result.title} · ` : ''}{result.scenes === 1
              ? t('webCopy.statsOne', { words: result.words })
              : t('webCopy.stats', { words: result.words, scenes: result.scenes })}
          </p>
        {/if}
      </div>
      <button
        type="button"
        class="x"
        aria-label={t('webCopy.close')}
        data-testid="web-copy-close"
        onclick={onclose}
      >
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="body">
      <div class="controls">
        <div class="tabs" role="tablist" aria-label={t('webCopy.format')}>
          <button
            type="button"
            role="tab"
            id="{uid}-tab-rich"
            aria-controls="{uid}-panel"
            class="tab"
            aria-selected={mode === 'rich'}
            data-testid="web-copy-mode-rich"
            onkeydown={onTabKey}
            onclick={() => (mode = 'rich')}
          >{t('webCopy.modeRichShort')}</button>
          <button
            type="button"
            role="tab"
            id="{uid}-tab-html"
            aria-controls="{uid}-panel"
            class="tab"
            aria-selected={mode === 'html'}
            data-testid="web-copy-mode-html"
            onkeydown={onTabKey}
            onclick={() => (mode = 'html')}
          >{t('webCopy.modeHtml')}</button>
          <button
            type="button"
            role="tab"
            id="{uid}-tab-md"
            aria-controls="{uid}-panel"
            class="tab"
            aria-selected={mode === 'markdown'}
            data-testid="web-copy-mode-md"
            onkeydown={onTabKey}
            onclick={() => (mode = 'markdown')}
          >{t('webCopy.modeMarkdown')}</button>
        </div>
        {#if mode === 'rich'}
          <p class="mode-hint">{t('webCopy.modeRich')}</p>
        {/if}

        <div class="opts">
          <label class="opt-row">
            <input type="checkbox" bind:checked={includeTitle} data-testid="web-copy-include-title" />
            <span>{t('webCopy.includeTitle')}</span>
          </label>
          <label class="opt-row">
            <input type="checkbox" bind:checked={includeAuthorNotes} data-testid="web-copy-include-notes" />
            <span>{t('webCopy.includeNotes')}</span>
          </label>
        </div>

        <fieldset class="breaks">
          <legend class="label-caps">{t('webCopy.sceneBreak')}</legend>
          <div class="break-row">
            {#each BREAKS as [val, key] (val)}
              <label class="opt-row">
                <input
                  type="radio"
                  name="{uid}-brk"
                  value={val}
                  checked={breakStyle === val}
                  onchange={() => (breakStyle = val)}
                />
                <span>{t(key)}</span>
              </label>
            {/each}
          </div>
        </fieldset>

        {#if result}
          <div class="standalone">
            {#if result.title}
              <button type="button" class="quiet-button" data-testid="web-copy-title-btn" disabled={!!error || loading} onclick={() => void copyTitle()}>
                {t('webCopy.copyTitle')}
              </button>
            {/if}
            {#if result.note_before_html}
              <button type="button" class="quiet-button" data-testid="web-copy-note-before-btn" disabled={!!error || loading} onclick={() => void copyNote('before')}>
                {t('webCopy.copyNoteBefore')}
              </button>
            {/if}
            {#if result.note_after_html}
              <button type="button" class="quiet-button" data-testid="web-copy-note-after-btn" disabled={!!error || loading} onclick={() => void copyNote('after')}>
                {t('webCopy.copyNoteAfter')}
              </button>
            {/if}
          </div>

          <div class="notices" aria-live="polite">
            {#if includeAuthorNotes && !loading && !result.note_before_html && !result.note_after_html}
              <p class="notice" data-testid="web-copy-no-notes">{t('webCopy.noNotesHint')}</p>
            {/if}
            {#if result.excluded_scenes > 0}
              <p class="notice" data-testid="web-copy-excluded">{t('webCopy.noticeExcluded', { count: result.excluded_scenes })}</p>
            {/if}
            {#if result.images_omitted > 0}
              <p class="notice" data-testid="web-copy-images">{t('webCopy.noticeImages', { count: result.images_omitted })}</p>
            {/if}
            {#if result.pending_suggestions > 0}
              <p class="notice warn" data-testid="web-copy-suggestions">{t('webCopy.noticeSuggestions', { count: result.pending_suggestions })}</p>
            {/if}
            {#if result.notes_joined_before > 1}
              <p class="notice">{t('webCopy.noticeJoinedBefore', { count: result.notes_joined_before })}</p>
            {/if}
            {#if result.notes_joined_after > 1}
              <p class="notice">{t('webCopy.noticeJoinedAfter', { count: result.notes_joined_after })}</p>
            {/if}
          </div>
        {/if}
      </div>

      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="preview-wrap"
        id="{uid}-panel"
        data-testid="web-copy-preview"
        tabindex="0"
        role="tabpanel"
        aria-labelledby={mode === 'rich' ? `${uid}-tab-rich` : mode === 'html' ? `${uid}-tab-html` : `${uid}-tab-md`}
      >
        {#if error}
          <p class="err" role="alert">{error}</p>
        {:else if loading && !result}
          <p class="muted">{t('webCopy.preparing')}</p>
        {:else if result}
          {#if mode === 'rich'}
            <div class="rich-preview">{@html result.html}</div>
          {:else if mode === 'html'}
            <pre class="code-preview">{result.html}</pre>
          {:else}
            <pre class="code-preview">{result.markdown}</pre>
          {/if}
        {/if}
      </div>
    </div>

    <footer class="foot">
      <button type="button" class="quiet-button" onclick={onclose}>{t('webCopy.close')}</button>
      <button
        type="button"
        class="btn-action"
        data-testid="web-copy-primary"
        disabled={!result || loading || !!error || result.scenes === 0}
        onclick={() => void copyMain()}
      >
        {mode === 'rich' ? t('webCopy.copyRich') : mode === 'html' ? t('webCopy.copyHtml') : t('webCopy.copyMarkdown')}
      </button>
    </footer>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 64;
    background: color-mix(in srgb, var(--bg) 52%, transparent);
  }
  .modal {
    position: fixed;
    inset: 50% auto auto 50%;
    transform: translate(-50%, -50%);
    z-index: 65;
    width: min(680px, calc(100vw - 32px));
    max-height: min(82vh, 760px);
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-sheet);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    box-shadow: 0 24px 64px -24px var(--shadow);
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 20px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-size: 21px;
    font-weight: 400;
    letter-spacing: -0.005em;
  }
  .sub {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .x {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .x:hover {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 14px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .controls {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    max-width: 100%;
    gap: 4px;
    padding: 3px;
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    align-self: flex-start;
  }
  .mode-hint {
    margin: -4px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .tab {
    padding: 6px 12px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--ink-2);
  }
  .tab[aria-selected='true'] {
    background: var(--bg);
    color: var(--ink);
    font-weight: 500;
    box-shadow: 0 1px 2px var(--line-soft);
  }
  .opts,
  .break-row,
  .standalone {
    display: flex;
    flex-wrap: wrap;
    gap: 10px 16px;
    align-items: center;
  }
  .opt-row {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 13px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .opt-row input {
    accent-color: var(--akari);
  }
  .standalone .quiet-button {
    padding: 5px 11px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: transparent;
    color: var(--ink-2);
    font-size: 13px;
    cursor: pointer;
  }
  .standalone .quiet-button:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .breaks {
    margin: 0;
    padding: 0;
    border: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .notices {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .notice {
    margin: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .notice.warn {
    color: var(--kaki);
  }
  .preview-wrap {
    flex: 1;
    min-height: 160px;
    max-height: 360px;
    overflow: auto;
    padding: 14px 16px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line-soft);
    background: var(--bg);
  }
  .rich-preview {
    font-size: 14px;
    line-height: 1.65;
    color: var(--ink);
  }
  .code-preview {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: ui-monospace, monospace;
    font-size: 12px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .muted {
    margin: 0;
    font-size: 13px;
    color: var(--ink-3);
  }
  .err {
    margin: 0;
    font-size: 13px;
    color: var(--shu);
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding: 12px 20px;
    border-top: 1px solid var(--line-soft);
  }
  :global([data-mobile-form='phone']) .modal,
  :global([data-mobile-form='phone-land']) .modal {
    inset: calc(8px + var(--safe-top, 0px)) 8px calc(8px + var(--safe-bottom, 0px) + var(--kb, 0px)) 8px;
    transform: none;
    width: auto;
    max-height: none;
  }
  :global([data-mobile-form='phone']) .x,
  :global([data-mobile-form='phone-land']) .x {
    min-width: 44px;
    min-height: 44px;
  }
  :global([data-mobile-form='phone']) .opt-row,
  :global([data-mobile-form='phone-land']) .opt-row,
  :global([data-mobile-form='phone']) .tab,
  :global([data-mobile-form='phone-land']) .tab,
  :global([data-mobile-form='phone']) .foot button,
  :global([data-mobile-form='phone-land']) .foot button,
  :global([data-mobile-form='phone']) .standalone button,
  :global([data-mobile-form='phone-land']) .standalone button {
    min-height: 44px;
  }
  @media (pointer: coarse) {
    .x {
      min-width: 44px;
      min-height: 44px;
    }
    .opt-row,
    .tab,
    .foot button,
    .standalone button {
      min-height: 44px;
    }
  }
</style>
