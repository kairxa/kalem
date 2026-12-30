<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { messages, t, type MessageKey } from '../../i18n';
  import type { BinderNode, ImportKind } from '../../ipc';
  import { isDestinationRefusal } from '../../importRefusals';
  import { binder } from '../../stores/binder.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { countsText, importer, issueGroups } from '../../stores/import.svelte';
  import Icon from '../ui/Icon.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  let { open, opener: given = null, onclose }: { open: boolean; opener?: HTMLElement | null; onclose: () => void } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let bodyEl = $state<HTMLElement | null>(null);
  let hasMoreBelow = $state(false);
  let toDesk = false;

  function syncScroll() {
    if (!bodyEl) {
      hasMoreBelow = false;
      return;
    }
    hasMoreBelow = bodyEl.scrollHeight - bodyEl.scrollTop - bodyEl.clientHeight > 4;
  }

  $effect(() => {
    if (!open || !bodyEl) {
      hasMoreBelow = false;
      return;
    }
    void report;
    void groups.length;
    void importer.error;
    const el = bodyEl;
    const frame = requestAnimationFrame(syncScroll);
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(syncScroll) : null;
    ro?.observe(el);
    if (el.firstElementChild) ro?.observe(el.firstElementChild);
    return () => {
      cancelAnimationFrame(frame);
      ro?.disconnect();
    };
  });

  const KINDS: [ImportKind, MessageKey, MessageKey][] = [
    ['scrivener', 'import.kind.scrivener', 'import.kind.scrivenerHint'],
    ['markdown', 'import.kind.markdown', 'import.kind.markdownHint'],
    ['docx', 'import.kind.docx', 'import.kind.docxHint'],
  ];

  const report = $derived(importer.report);
  const groups = $derived(report ? issueGroups(report.issues) : []);
  const titleError = $derived(!!importer.error && importer.errorKind === 'already_exists');
  const destError = $derived(!!importer.error && isDestinationRefusal(importer.errorCode));
  const sourceError = $derived(
    !!importer.error && !destError && (importer.errorKind === 'not_found' || importer.errorKind === 'invalid' || importer.errorKind === 'format'),
  );
  const footerError = $derived(!!importer.error && !titleError && !sourceError);
  const savedParts = $derived.by(() => {
    const template = t('import.reportSaved', { path: '\0' });
    const at = template.indexOf('\0');
    return at >= 0 ? { before: template.slice(0, at), after: template.slice(at + 1) } : { before: template, after: '' };
  });

  function itemText(issue: { kind: string; item: string }): string {
    if (issue.item === 'snapshots_capped') return t('import.snapshotsCappedItem');
    if (issue.kind !== 'unsupported') return issue.item;
    const key = `import.feature.${issue.item}`;
    return key in messages.en ? t(key as MessageKey) : issue.item;
  }
  function detailText(issue: { item: string; detail: string | null }): string | null {
    if (!issue.detail) return null;
    if (issue.item === 'snapshots_capped') {
      const [written, total] = issue.detail.split('/');
      if (written && total) return t('import.snapshotsCappedDetail', { written, total });
    }
    return issue.detail;
  }
  const progressText = $derived.by(() => {
    const p = importer.progress;
    if (!p) return '';
    return p.stage === 'reading' ? t('import.reading', { done: p.done, total: p.total }) : t('import.writing');
  });

  $effect(() => {
    if (!open || !sheet) return;
    const opener = untrack(() => given ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      toDesk = false;
      (sheet?.querySelector<HTMLElement>('input[type="radio"]:checked:not(:disabled)') ?? tabbables()[0] ?? sheet)?.focus();
    });
    return () => {
      importer.reset();
      if (toDesk) void focusDesk();
      else if (opener?.isConnected) opener.focus();
    };
  });

  $effect(() => {
    if (!open || !importer.running || !sheet) return;
    let live = true;
    void tick().then(() => {
      if (!live || !open || !importer.running || !sheet) return;
      const active = document.activeElement;
      if (!sheet.contains(active) || (active instanceof HTMLElement && active.matches(':disabled'))) {
        (tabbables()[0] ?? sheet).focus();
      }
    });
    return () => {
      live = false;
    };
  });

  async function focusDesk() {
    await tick();
    const first = firstDoc();
    if (first && !editorSession.activeId) await binder.select(first, { holdInput: true });
    await tick();
    editorSession.focus();
  }

  function firstDoc(): string | null {
    const walk = (nodes: BinderNode[]): string | null => {
      for (const n of nodes) {
        const hit = n.kind === 'doc' ? n.id : walk(n.children);
        if (hit) return hit;
      }
      return null;
    };
    return walk(binder.tree?.manuscript.children ?? []);
  }

  function close() {
    if (importer.running) return;
    if (importer.report) toDesk = true;
    onclose();
  }

  function done() {
    toDesk = true;
    onclose();
  }

  async function run() {
    if (await importer.run()) {
      await tick();
      sheet?.querySelector<HTMLElement>('[data-testid="import-done"]')?.focus();
    }
  }

  function tabbables(): HTMLElement[] {
    return sheetTabbables(sheet);
  }

  function onWindowKey(e: KeyboardEvent) {
    if (!open || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
    if (sheet?.contains(document.activeElement)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
    } else if (e.key === 'Tab') {
      trapSheetTab(e, sheet, tabbables());
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key === 'Enter' && e.target instanceof HTMLInputElement && e.target.type === 'text') {
      e.preventDefault();
      if (importer.canRun) void run();
      return;
    }
    if (e.key !== 'Tab') return;
    trapSheetTab(e, sheet, tabbables());
  }
</script>

<svelte:window onkeydown={onWindowKey} />

{#if open}
  <div class="scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog" data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    aria-busy={importer.running}
    tabindex="-1"
    data-testid="import-sheet"
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <h2 id="{uid}-title">{t('import.title')}</h2>
      <button class="x" title={t('import.close')} aria-label={t('import.close')} data-testid="import-close" disabled={importer.running} onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </header>

    {#if report}
      <div class="body-wrap">
        <div class="body" bind:this={bodyEl} onscroll={syncScroll}>
          <div class="body-inner">
            <section class="report" data-testid="import-report" aria-labelledby="{uid}-report">
              <h3 class="report-title" id="{uid}-report">{t('import.reportTitle', { title: report.title })}</h3>
              <p class="counts" data-testid="import-report-counts">{countsText(report)}</p>
              {#if groups.length}
                <h3 class="label-caps">{t('import.issuesTitle')}</h3>
                {#each groups as group (group.kind)}
                  <div class="issue-group">
                    <h4>{t(`import.issue.${group.kind}` as MessageKey)}</h4>
                    <ul>
                      {#each group.issues as issue, i (i)}
                        <li class="issue" data-testid="import-issue" data-kind={issue.kind}>
                          <span class="item">{itemText(issue)}</span>
                          {#if detailText(issue)}<span class="detail">{detailText(issue)}</span>{/if}
                        </li>
                      {/each}
                    </ul>
                  </div>
                {/each}
              {:else}
                <p class="none">{t('import.noIssues')}</p>
              {/if}
              <p class="saved">{savedParts.before}<code class="report-path">{report.saved_to}</code>{savedParts.after}</p>
            </section>
          </div>
        </div>
      </div>
      <footer class="foot" class:more-below={hasMoreBelow}>
        <button class="btn-action run" data-testid="import-done" onclick={done}>{t('import.done')}</button>
      </footer>
    {:else}
      <div class="body-wrap">
        <div class="body" bind:this={bodyEl} onscroll={syncScroll}>
          <div class="body-inner">
            <p class="lede">{t('import.lede')}</p>
            <fieldset class="group" data-testid="import-kind" disabled={importer.running}>
              <legend class="label-caps caps">{t('import.kind')}</legend>
              {#each KINDS as [value, label, hint] (value)}
                <label class="choice">
                  <input
                    type="radio"
                    name="{uid}-kind"
                    {value}
                    aria-describedby="{uid}-{value}-hint"
                    checked={importer.kind === value}
                    onchange={() => importer.setKind(value)}
                  />
                  <span class="choice-text">
                    <span class="choice-label">{t(label)}</span>
                    <span class="hint" id="{uid}-{value}-hint">{t(hint)}</span>
                  </span>
                </label>
              {/each}
            </fieldset>

            <div class="group" role="group" aria-labelledby="{uid}-source">
              <h3 class="label-caps" id="{uid}-source">{t('import.source')}</h3>
              <div class="source">
                <p class="path" data-testid="import-source-path" title={importer.source ?? undefined}>{importer.source ?? ''}</p>
                {#if !importer.source}<p class="path none">{t('import.noSource')}</p>{/if}
                <button
                  class="quiet-button"
                  data-testid="import-choose"
                  disabled={importer.running}
                  aria-describedby={sourceError ? `${uid}-error` : undefined}
                  onclick={() => void importer.choose()}>{t('import.choose')}</button
                >
              </div>
              {#if sourceError && importer.error}
                <div class="field-error" id="{uid}-error">
                  <p role="alert" data-testid="import-error">{importer.error.text}</p>
                  {#if importer.errorTranslated && importer.error.detail}
                    <p class="fix">{importer.error.detail}</p>
                  {:else}
                    <p class="fix">{t(importer.kind === 'docx' ? 'import.fix.sourceDocx' : 'import.fix.source')}</p>
                    {#if importer.error.detail}
                      <details class="diag">
                        <summary>{t('import.details')}</summary>
                        <pre>{importer.error.detail}</pre>
                      </details>
                    {/if}
                  {/if}
                </div>
              {/if}
              <div class="field">
                <label for="{uid}-name">{t('import.titleLabel')}</label>
                <input
                  id="{uid}-name"
                  type="text"
                  class="text"
                  data-testid="import-title"
                  aria-invalid={titleError || undefined}
                  aria-describedby={titleError ? `${uid}-error` : undefined}
                  bind:value={importer.title}
                  oninput={() => {
                    if (titleError) importer.clearError();
                  }}
                  disabled={importer.running}
                  autocomplete="off"
                  spellcheck="false"
                />
                {#if titleError && importer.error}
                  <div class="field-error" id="{uid}-error">
                    <p role="alert" data-testid="import-error">{importer.error.text}</p>
                    <p class="fix">{t('import.fix.already_exists')}</p>
                    {#if importer.error.detail}
                      <details class="diag">
                        <summary>{t('import.details')}</summary>
                        <pre>{importer.error.detail}</pre>
                      </details>
                    {/if}
                  </div>
                {/if}
              </div>
            </div>
          </div>
        </div>
      </div>

      <footer class="foot" class:more-below={hasMoreBelow}>
        {#if footerError && importer.error}
          <div class="error" id="{uid}-error">
            <p role="alert" data-testid="import-error">{destError && importer.error.detail ? importer.error.detail : importer.error.text}</p>
            {#if destError}
              <p class="fix">{t('import.fix.nested')}</p>
            {:else if importer.error.detail}
              <details class="diag">
                <summary>{t('import.details')}</summary>
                <pre>{importer.error.detail}</pre>
              </details>
            {/if}
          </div>
        {/if}
        {#if importer.running}
          {@const p = importer.progress}
          {@const indeterminate = !p || p.stage !== 'reading' || !p.total}
          <div
            class="progress"
            role="progressbar"
            aria-label={t('import.progress')}
            aria-valuemin={0}
            aria-valuemax={indeterminate ? undefined : p.total}
            aria-valuenow={indeterminate ? undefined : p.done}
            aria-valuetext={progressText || undefined}
            data-testid="import-progress"
          >
            <span class="bar"><i style:width={!p ? '0%' : indeterminate ? undefined : `${(100 * p.done) / p.total}%`} class:writing={!!p && p.stage !== 'reading'}></i></span>
            <span class="ptext">{progressText}</span>
          </div>
        {/if}
        <button
          class="btn-action run"
          data-testid="import-run"
          disabled={!importer.canRun}
          aria-describedby={importer.error ? `${uid}-error` : undefined}
          onclick={() => void run()}>{t('import.run')}</button
        >
      </footer>
    {/if}
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.24s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.32s var(--ease);
    outline: none;
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 22px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .body-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 22px 24px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .choice:has(input:disabled),
  .quiet-button:disabled,
  .text:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .x {
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .x:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .x:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .x:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .lede {
    margin: 0 0 16px;
    font-family: var(--serif);
    font-size: 15px;
    line-height: 1.55;
    color: var(--ink-2);
    text-wrap: pretty;
  }
  .group {
    border: 0;
    border-top: 1px solid var(--line-soft);
    margin: 0;
    padding: 16px 0 6px;
    min-width: 0;
  }
  .group h3,
  legend.caps {
    margin: 0 0 10px;
    padding: 0;
    font-weight: 400;
  }
  fieldset.group {
    padding-top: 0;
  }
  fieldset.group legend {
    float: left;
    width: 100%;
    padding-top: 16px;
  }
  fieldset.group legend + * {
    clear: both;
  }
  .choice {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 4px 0;
    color: var(--ink-2);
    cursor: pointer;
    transition: color 0.15s;
  }
  .choice:hover,
  .choice:has(input:checked) {
    color: var(--ink);
  }
  .choice:has(input:checked) .choice-label {
    font-weight: 500;
  }
  .choice input {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    flex: none;
    margin: 3px 0 0;
    width: 14px;
    height: 14px;
    border-radius: 999px;
    border: 1px solid var(--ink-3);
    background: var(--bg);
    cursor: inherit;
    transition: border-color 0.15s;
  }
  .choice:hover input:not(:checked):not(:disabled) {
    border-color: var(--ink-2);
  }
  .choice input:checked {
    border-color: var(--akari);
  }
  .choice input:checked::after {
    content: '';
    position: absolute;
    inset: 3px;
    border-radius: 999px;
    background: var(--akari);
  }
  .choice input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .choice-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .hint {
    font-size: 12px;
    line-height: 1.4;
    color: var(--ink-3);
  }
  .source {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 14px;
  }
  .path {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-size: 13px;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .path:empty {
    display: none;
  }
  .path.none {
    color: var(--ink-3);
    font-style: italic;
  }
  .quiet-button {
    flex: none;
    padding: 4px 12px;
    border: 1px solid color-mix(in srgb, var(--ink-3) 72%, var(--bg-drawer));
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
    transition:
      background-color 0.15s,
      color 0.15s,
      border-color 0.15s;
  }
  .quiet-button:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .quiet-button:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 14px;
  }
  .field label {
    margin-bottom: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .text {
    width: 100%;
    padding: 6px 9px;
    background: var(--bg);
    border: 1px solid color-mix(in srgb, var(--ink-3) 72%, var(--bg-drawer));
    border-radius: 4px;
    color: var(--ink);
    font-family: var(--serif);
    font-size: 16px;
  }
  .text[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .text:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 0;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .text[aria-invalid='true']:focus-visible {
    border-color: var(--shu);
    outline-color: var(--shu);
  }
  .field-error {
    margin: 6px 0 4px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  .field-error p {
    margin: 0;
  }
  .field-error .fix {
    margin-top: 2px;
    color: var(--ink-2);
  }
  .diag {
    margin-top: 4px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .diag summary {
    cursor: pointer;
    user-select: none;
  }
  .diag summary:hover {
    color: var(--ink-2);
  }
  .diag summary:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: 3px;
  }
  .diag pre {
    margin: 4px 0 0;
    padding: 6px 8px;
    border-radius: 4px;
    background: var(--bg);
    border: 1px solid var(--line-soft);
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 11.5px;
    line-height: 1.4;
    color: var(--ink-3);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .foot {
    position: relative;
    z-index: 1;
    flex: none;
    padding: 14px 22px 20px;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    gap: 10px;
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .foot.more-below {
    border-top-color: var(--line);
    box-shadow: 0 -8px 18px -8px color-mix(in oklch, var(--shadow) 65%, transparent);
  }
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  .error p {
    margin: 0;
  }
  .error .fix {
    margin-top: 2px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    display: block;
    height: 2px;
    background: var(--line-soft);
    border-radius: 1px;
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--akari);
    transition: width 0.2s var(--ease);
  }
  .bar i.writing {
    width: 42% !important;
    animation: writing-slide 1.2s var(--ease) infinite;
  }
  .ptext {
    min-height: 1.4em;
    font-size: 12px;
    color: var(--ink-2);
  }
  .run {
    align-self: flex-end;
  }
  .report {
    padding: 2px 0 12px;
  }
  .report-title {
    margin: 0 0 6px;
    font-family: var(--serif);
    font-size: 15px;
    font-weight: 400;
    color: var(--ink-2);
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .counts {
    margin: 0 0 18px;
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink);
  }
  .report h3 {
    margin: 0 0 10px;
    font-weight: 400;
  }
  .issue-group {
    margin-bottom: 14px;
  }
  .issue-group h4 {
    margin: 0 0 4px;
    font-size: 13px;
    font-weight: 400;
    color: var(--ink-2);
  }
  .issue-group ul {
    list-style: none;
    margin: 0;
    padding: 0 0 0 10px;
    border-left: 1px solid var(--line-soft);
  }
  .issue {
    display: flex;
    flex-direction: column;
    padding: 2px 0;
    font-size: 13px;
    color: var(--ink);
    overflow-wrap: anywhere;
  }
  .issue .detail {
    font-size: 12px;
    color: var(--ink-3);
  }
  .none,
  .saved {
    margin: 0 0 12px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-3);
    overflow-wrap: anywhere;
  }
  .report-path {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 0.94em;
    overflow-wrap: anywhere;
    hyphens: none;
  }
  @keyframes writing-slide {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(260%);
    }
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
      opacity: 0;
    }
  }
  @keyframes fade {
    from {
      opacity: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .sheet,
    .scrim {
      animation: none;
    }
    .bar i {
      transition: none;
    }
    .bar i.writing {
      width: 100% !important;
      animation: none;
    }
  }
</style>
