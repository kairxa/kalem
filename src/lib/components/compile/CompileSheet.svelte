<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { compileChecks } from '../../editor/extensions';
  import { t, type MessageKey } from '../../i18n';
  import type { CompileComments, CompileFormat, CompileParagraphs, CompileSuggestions, PageSize } from '../../ipc';
  import { isMobileOs } from '../../platform';
  import { binder } from '../../stores/binder.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { BUNDLED_FONT, compile, countText, folderOptions, FORMAT_LABEL, FORMATS, scopeOf, scopeValue, USES } from '../../stores/compile.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { editorialModals } from '../../stores/editorialModals.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { storyboardStore } from '../../storyboard/store.svelte';
  import { publishHooks } from '../../publish/hooks';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';
  import CompileEpubMeta from './CompileEpubMeta.svelte';

  let { open, opener: given = null, onclose }: { open: boolean; opener?: HTMLElement | null; onclose: () => void } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let bodyEl = $state<HTMLElement | null>(null);
  let hasMoreBelow = $state(false);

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
    void format;
    void preset;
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

  const DOCX_PAGES: [PageSize, MessageKey][] = [
    ['a5', 'compile.pageA5'],
    ['a4', 'compile.pageA4'],
    ['letter', 'compile.pageLetter'],
    ['trade', 'compile.pageTrade'],
  ];
  const PDF_PAGES: [PageSize, MessageKey][] = [
    ['a5', 'compile.pageA5'],
    ['trade', 'compile.pageTrade'],
    ['kdp_5x8', 'compile.pageKdp5x8'],
    ['kdp_525x8', 'compile.pageKdp525x8'],
    ['kdp_55x85', 'compile.pageKdp55x85'],
    ['id_13x19', 'compile.pageId13x19'],
    ['id_14x20', 'compile.pageId14x20'],
    ['a4', 'compile.pageA4'],
    ['letter', 'compile.pageLetter'],
  ];
  const PAGE_LABEL: Record<PageSize, MessageKey> = {
    a5: 'compile.pageA5',
    a4: 'compile.pageA4',
    letter: 'compile.pageLetter',
    trade: 'compile.pageTrade',
    kdp_5x8: 'compile.pageKdp5x8',
    kdp_525x8: 'compile.pageKdp525x8',
    kdp_55x85: 'compile.pageKdp55x85',
    id_13x19: 'compile.pageId13x19',
    id_14x20: 'compile.pageId14x20',
  };
  const PARAGRAPHS: [CompileParagraphs, MessageKey][] = [
    ['book', 'compile.paragraphsBook'],
    ['spaced', 'compile.paragraphsSpaced'],
  ];

  const preset = $derived(compile.preset);
  const format = $derived(compile.format);
  const pageOptions = $derived((format === 'pdf' ? PDF_PAGES : DOCX_PAGES).map(([value, key]) => ({ value, label: t(key) })));
  const studioActive = $derived(format === 'pdf' && !!preset?.interior);

  async function resetSimpleLayout(): Promise<void> {
    if (!preset || !preset.interior) return;
    const next = { ...$state.snapshot(preset) };
    delete next.interior;
    const ok = await compile.savePdfPreset(next);
    if (!ok) ui.toast(t('bookStudio.saveError'), 'error');
  }
  const suggestionOptions = $derived<SelectOption[]>([
    { value: 'accept', label: t('compile.suggestionsAccept') },
    { value: 'reject', label: t('compile.suggestionsReject') },
    { value: 'marked', label: t(format === 'docx' ? 'compile.suggestionsMarkedDocx' : 'compile.suggestionsMarked') },
  ]);
  const commentOptions = $derived<SelectOption[]>([
    { value: 'drop', label: t('compile.commentsDrop') },
    { value: 'keep', label: t(format === 'docx' ? 'compile.commentsKeepDocx' : 'compile.commentsKeepMd') },
  ]);
  const folders = $derived(folderOptions(binder.tree));
  let warnings = $state.raw<string[]>([]);
  $effect(() => {
    const scope = open && !compile.running ? preset?.scope : null;
    let live = !!scope;
    warnings = [];
    if (scope) {
      void Promise.allSettled([...compileChecks].map((c) => c(scope))).then((results) => {
        if (!live) return;
        warnings = results.flatMap((r) => (r.status === 'fulfilled' ? r.value : []));
      });
    }
    return () => (live = false);
  });
  const count = $derived(compile.count);
  const comicDocs = $derived(compile.comicDocs);
  const comicOnly = $derived(comicDocs.length > 0 && (count?.docs ?? 0) === 0);
  let chosenComicId = $state('');
  const activeComicId = $derived.by(() => {
    if (chosenComicId && comicDocs.some((d) => d.id === chosenComicId)) return chosenComicId;
    const current = editorSession.activeId;
    if (current && comicDocs.some((d) => d.id === current)) return current;
    return comicDocs[0]?.id ?? '';
  });

  async function launchComicExport(kind: 'pdf' | 'drawing' | 'sheet'): Promise<void> {
    const chapterId = activeComicId;
    if (!chapterId) return;
    const session = project.session;
    ui.closeNarrowContents();
    onclose();
    ui.view = 'write';
    if (editorSession.activeId !== chapterId) await binder.select(chapterId);
    if (session !== project.session || editorSession.activeId !== chapterId || ui.view !== 'write') return;
    storyboardStore.pendingExport = { session, docId: chapterId, openSeq: editorSession.openSeq, kind };
  }
  const fonts = $derived.by(() => {
    const installed = compile.fonts ?? [];
    const list = [BUNDLED_FONT, ...installed];
    const saved = preset?.font;
    const missing = !!saved && !list.includes(saved);
    return { list: missing ? [BUNDLED_FONT, saved, ...installed] : list, missing: missing && compile.fonts !== null && format === 'pdf' ? saved : null };
  });

  $effect(() => {
    if (!open || !sheet) return;
    let live = true;
    const opener = untrack(() => given ?? document.activeElement) as HTMLElement | null;
    untrack(() => {
      void compile.load().then(() => {
        if (!live || !sheet) return;
        if (editorialModals.consumeQueuedBookStudio(project.session)) {
          if (!compile.running && !compile.coverBusy && compile.drafts?.pdf) {
            compile.setFormat('pdf');
            editorialModals.openBookStudio();
            return;
          }
        }
        const first = comicOnly
          ? sheet.querySelector<HTMLElement>('[data-testid="compile-comic-pdf"], [data-testid="compile-comic-sheet"]')
          : sheet.querySelector<HTMLElement>('input[type="radio"]:checked:not(:disabled)');
        (first ?? tabbables()[0] ?? sheet).focus();
      });
      (tabbables()[0] ?? sheet)?.focus();
    });
    return () => {
      live = false;
      chosenComicId = '';
      editorialModals.clearQueuedBookStudio();
      compile.close();
      if (opener?.isConnected) opener.focus();
    };
  });

  $effect(() => {
    if (!open || !compile.running || !sheet) return;
    let live = true;
    void tick().then(() => {
      if (!live || !open || !compile.running || !sheet) return;
      const active = document.activeElement;
      if (!sheet.contains(active) || (active instanceof HTMLElement && active.matches(':disabled'))) {
        (tabbables()[0] ?? sheet).focus();
      }
    });
    return () => {
      live = false;
    };
  });

  $effect(() => {
    void binder.tree;
    void collections.list;
    if (open) untrack(() => compile.fixScopes());
  });

  function tabbables(): HTMLElement[] {
    return sheetTabbables(sheet);
  }

  function onWindowKey(e: KeyboardEvent) {
    if (!open || editorialModals.bookStudioOpen || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
    if (sheet?.contains(document.activeElement)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      onclose();
    } else if (e.key === 'Tab') {
      trapSheetTab(e, sheet, tabbables());
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (editorialModals.bookStudioOpen || e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key !== 'Tab') return;
    trapSheetTab(e, sheet, tabbables());
  }

  const scopeOptions = $derived.by<SelectOption[]>(() => {
    const base: SelectOption[] = [
      { value: 'manuscript', label: t('compile.scopeManuscript') },
      ...folders.map((f) => ({ value: `folder:${f.id}`, label: f.title, group: t('compile.scopeFolders'), depth: f.depth })),
      ...collections.list.map((c) => ({ value: `collection:${c.id}`, label: c.name, group: t('compile.scopeCollections') })),
    ];
    const job = compile.running ? compile.activeJob : null;
    if (job && job.scope.kind !== 'manuscript' && job.scopeLabel) {
      const val = scopeValue(job.scope);
      const idx = base.findIndex((o) => o.value === val);
      if (idx >= 0) {
        base[idx] = { ...base[idx], label: job.scopeLabel };
      } else {
        base.push({
          value: val,
          label: job.scopeLabel,
          group: job.scope.kind === 'collection' ? t('compile.scopeCollections') : t('compile.scopeFolders'),
        });
      }
    }
    return base;
  });
  const activeJobLabel = $derived.by(() => {
    const job = compile.activeJob ?? (preset ? { format, scope: preset.scope, scopeLabel: null } : null);
    if (!job) return '';
    const scopeLabel =
      (job.scope.kind !== 'manuscript' && job.scopeLabel) ||
      scopeOptions.find((o) => o.value === scopeValue(job.scope))?.label ||
      t('compile.scopeManuscript');
    return `${t(FORMAT_LABEL[job.format])} · ${scopeLabel}`;
  });
  const progressText = $derived.by(() => {
    const p = compile.progress;
    if (!p) return '';
    return p.stage === 'reading' ? t('compile.reading', { done: p.done, total: p.total }) : t('compile.writing');
  });
</script>

<svelte:window onkeydown={onWindowKey} />

{#if open}
  <div class="scrim" role="presentation" onclick={onclose}></div>
  <div
    class="sheet"
    role="dialog" data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-testid="compile-sheet"
    inert={editorialModals.bookStudioOpen}
    bind:this={sheet}
    {onkeydown}
  >
    <header class="head">
      <h2 id="{uid}-title">{t('compile.title')}</h2>
      <button class="x" title={t('compile.close')} aria-label={t('compile.close')} data-testid="compile-close" onclick={onclose}>
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="body-wrap">
      <div class="body" bind:this={bodyEl} onscroll={syncScroll}>
        <div class="body-inner">
    {#snippet comicSection(first: boolean)}
      <div class="group comic-group" class:first role="group" aria-labelledby="{uid}-comic" data-testid="compile-comic-section">
        <h3 class="label-caps" id="{uid}-comic">{t('compile.comicHeading')}</h3>
        {#if !comicOnly}
          <p class="field-note">{t('compile.comicMixedNote')}</p>
        {/if}
        {#if comicDocs.length > 1}
          <div class="field">
            <label for="{uid}-comic-ch" id="{uid}-comic-ch-l">{t('compile.comicChapter')}</label>
            <Select
              id="{uid}-comic-ch"
              testid="compile-comic-chapter"
              labelledby="{uid}-comic-ch-l"
              value={activeComicId}
              options={comicDocs.map((d) => ({ value: d.id, label: d.title }))}
              onchange={(v) => (chosenComicId = v)}
            />
          </div>
        {:else if comicDocs[0]}
          <p class="comic-chapter" data-testid="compile-comic-chapter-name">{comicDocs[0].title}</p>
        {/if}
        <div class="comic-actions">
          {#if !isMobileOs()}
            <button type="button" class="comic-btn" class:primary={comicOnly} data-testid="compile-comic-pdf" onclick={() => void launchComicExport('pdf')}>
              {t('storyboard.pdfExportAction')}
            </button>
            <button type="button" class="comic-btn" data-testid="compile-comic-drawing" onclick={() => void launchComicExport('drawing')}>
              {t('storyboard.exportDrawingAction')}
            </button>
          {/if}
          <button type="button" class="comic-btn" class:primary={comicOnly && isMobileOs()} data-testid="compile-comic-sheet" onclick={() => void launchComicExport('sheet')}>
            {t('storyboard.chapterSheet')}
          </button>
        </div>
      </div>
    {/snippet}
    {#if comicOnly}
      {@render comicSection(true)}
    {/if}
    {#if preset}
      <fieldset class="config" disabled={compile.running}>
      <div class="group" class:first={!comicOnly}>
        <fieldset data-testid="compile-format">
          <legend class="label-caps caps">{t('compile.format')}</legend>
          <div class="choices grid">
            {#each FORMATS as f (f)}
              <label class="choice">
                <input type="radio" name="{uid}-format" value={f} data-format={f} checked={format === f} onchange={() => compile.setFormat(f as CompileFormat)} />
                <span class="choice-lbl" data-label={t(FORMAT_LABEL[f])}>{t(FORMAT_LABEL[f])}</span>
              </label>
            {/each}
          </div>
        </fieldset>
      </div>

      <div class="group" role="group" aria-labelledby="{uid}-what">
        <h3 class="label-caps" id="{uid}-what">{t('compile.scope')}</h3>
        <Select
          testid="compile-scope"
          labelledby="{uid}-what"
          describedby="{uid}-count"
          disabled={compile.running}
          value={scopeValue(preset.scope)}
          options={scopeOptions}
          onchange={(v) => compile.update({ scope: scopeOf(v) })}
        />
        <p class="count" id="{uid}-count" data-testid="compile-scope-count">{count ? countText(count) : ' '}</p>
        {#if compile.scopeGone.includes(format)}
          <p class="note warn" data-testid="compile-scope-gone">{t('compile.scopeGone')}</p>
        {/if}

        <label class="choice check">
          <input type="checkbox" data-testid="compile-front-matter" checked={preset.front_matter} onchange={(e) => compile.update({ front_matter: e.currentTarget.checked })} />
          {t('compile.frontMatter')}
        </label>
        <div class="field">
          <label for="{uid}-author">{t('compile.author')}</label>
          <input id="{uid}-author" type="text" class="text" data-testid="compile-author" placeholder={t('compile.authorPlaceholder')} bind:value={compile.author} autocomplete="off" />
        </div>
        {#if USES.cover(format)}
          <CompileEpubMeta disabled={compile.running} seriesErrorId="{uid}-series-num-err" />
        {/if}
      </div>

      <div class="group" role="group" aria-labelledby="{uid}-layout">
        <h3 class="label-caps" id="{uid}-layout">{t('compile.layout')}</h3>
        <fieldset data-testid="compile-paragraphs">
          <legend id="{uid}-look">{t('compile.paragraphs')}</legend>
          <div class="choices row">
            {#each PARAGRAPHS as [value, key] (value)}
              <label class="choice">
                <input type="radio" name="{uid}-paragraphs" {value} checked={preset.paragraphs === value} onchange={() => compile.update({ paragraphs: value })} />
                <span class="choice-lbl" data-label={t(key)}>{t(key)}</span>
              </label>
            {/each}
          </div>
        </fieldset>
        {#if studioActive && preset.interior}
          <div class="studio-card" data-testid="compile-studio-summary">
            <div class="studio-copy">
              <strong>{t('bookStudio.summaryTitle')}</strong>
              <span>{t(`bookStudio.preset.${preset.interior.preset}` as MessageKey)} · {t(PAGE_LABEL[preset.page])}</span>
            </div>
            <div class="studio-actions">
              {#if !isMobileOs()}
                <button type="button" class="quiet-button" data-testid="compile-book-studio-open" onclick={() => editorialModals.openBookStudio()}>
                  {t('bookStudio.edit')}
                </button>
              {/if}
              <button type="button" class="quiet-button" data-testid="compile-studio-reset" onclick={() => void resetSimpleLayout()}>
                {t('bookStudio.useSimple')}
              </button>
            </div>
          </div>
        {:else}
          {#if format === 'pdf' && !isMobileOs()}
            <div class="studio-launch">
              <button type="button" class="quiet-button" data-testid="compile-book-studio-open" onclick={() => editorialModals.openBookStudio()}>
                {t('bookStudio.openButton')}
              </button>
            </div>
          {/if}
          {#if USES.page(format)}
            <div class="field">
              <label for="{uid}-page" id="{uid}-page-l">{t('compile.page')}</label>
              <Select
                id="{uid}-page"
                testid="compile-page"
                labelledby="{uid}-page-l"
                disabled={compile.running}
                value={preset.page}
                options={pageOptions}
                onchange={(v) => compile.update({ page: v as PageSize })}
              />
            </div>
          {/if}
          {#if USES.font(format)}
            <div class="field">
              <label for="{uid}-font" id="{uid}-font-l">{t('compile.font')}</label>
              <Select
                id="{uid}-font"
                testid="compile-font"
                labelledby="{uid}-font-l"
                describedby={fonts.missing ? `${uid}-font-fallback` : undefined}
                disabled={compile.running}
                value={preset.font}
                options={fonts.list.map((family) => ({ value: family, label: family === fonts.missing ? t('compile.fontNotInstalled', { font: family }) : family }))}
                onchange={(v) => compile.update({ font: v })}
              />
              {#if fonts.missing}
                <p class="field-note" id="{uid}-font-fallback" data-testid="compile-font-fallback">
                  {t('compile.fontFallback', { font: fonts.missing })}
                </p>
              {/if}
            </div>
          {/if}
          {#if USES.heads(format)}
            <div class="choices row checks" class:has-note={format === 'docx'}>
              <label class="choice check">
                <input type="checkbox" data-testid="compile-running-heads" checked={preset.running_heads} onchange={(e) => compile.update({ running_heads: e.currentTarget.checked })} />
                {t('compile.runningHeads')}
              </label>
              <label class="choice check">
                <input type="checkbox" data-testid="compile-page-numbers" checked={preset.page_numbers} onchange={(e) => compile.update({ page_numbers: e.currentTarget.checked })} />
                {t('compile.pageNumbers')}
              </label>
              {#if format === 'docx'}
                <label class="choice check">
                  <input
                    type="checkbox"
                    data-testid="compile-docx-anchors"
                    checked={preset.scene_anchors !== false}
                    onchange={(e) => compile.update({ scene_anchors: e.currentTarget.checked ? undefined : false })}
                  />
                  {t('compile.docxAnchors')}
                </label>
              {/if}
            </div>
            {#if format === 'docx'}
              <p class="field-note docx-anchor-note">{t('compile.docxAnchorsHint')}</p>
            {/if}
          {/if}
        {/if}
        <div class="field">
          <label for="{uid}-suggestions" id="{uid}-suggestions-l">{t('compile.suggestions')}</label>
          <Select
            id="{uid}-suggestions"
            testid="compile-suggestions"
            labelledby="{uid}-suggestions-l"
            disabled={compile.running}
            value={preset.suggestions}
            options={suggestionOptions}
            onchange={(v) => compile.update({ suggestions: v as CompileSuggestions })}
          />
        </div>
        {#if USES.comments(format)}
          <div class="field">
            <label for="{uid}-comments" id="{uid}-comments-l">{t('compile.comments')}</label>
            <Select
              id="{uid}-comments"
              testid="compile-comments"
              labelledby="{uid}-comments-l"
              disabled={compile.running}
              value={preset.comments}
              options={commentOptions}
              onchange={(v) => compile.update({ comments: v as CompileComments })}
            />
          </div>
        {/if}
      </div>
      </fieldset>
    {/if}
    {#if comicDocs.length > 0 && !comicOnly}
      {@render comicSection(false)}
    {/if}
    {#if publishHooks.compileDiscoveryCard}
      {@const PublishCard = publishHooks.compileDiscoveryCard}
      <PublishCard onopen={() => (ui.compileOpen = false)} />
    {/if}
        </div>
      </div>
    </div>

    <footer class="foot" class:more-below={hasMoreBelow}>
      {#if compile.error}
        <p class="error" id="{uid}-error" role="alert" data-testid="compile-error">{compile.error}</p>
      {/if}
      {#if compile.progress}
        {@const p = compile.progress}
        {@const writing = p.stage !== 'reading' || p.total === 0}
        <div class="progress-wrap">
          {#if activeJobLabel}
            <p class="job-meta" data-testid="compile-job-meta">{activeJobLabel}</p>
          {/if}
          <div
            class="progress"
            role="progressbar"
            aria-label={t('compile.progress')}
            aria-valuemin={0}
            aria-valuemax={writing ? undefined : p.total}
            aria-valuenow={writing ? undefined : p.done}
            aria-valuetext={progressText}
            data-testid="compile-progress"
          >
            <span class="bar"><i style:width={writing ? undefined : `${(100 * p.done) / p.total}%`} class:writing></i></span>
            <span class="ptext">{progressText}</span>
          </div>
        </div>
      {/if}
      {#each warnings as w (w)}
        <p class="note warn" data-testid="compile-warning">{w}</p>
      {/each}
      {#if compile.nothing && !compile.running}
        <p class="note" id="{uid}-nothing" data-testid="compile-nothing">{t(comicOnly ? 'compile.comicOnlyNote' : 'compile.nothing')}</p>
      {/if}
      <div class="foot-actions">
        {#if !comicOnly && !compile.running && !isMobileOs()}
          <div class="quick-tools">
            {#if format === 'docx'}
              <button type="button" class="quiet-button" data-testid="compile-docx-review" onclick={() => { onclose(); editorialModals.openDocxReview(); }}>
                {t('docxReview.openAction')}
              </button>
            {:else if format === 'html' && binder.tree && preset}
              {@const webCopyUnsupported = preset.scope.kind === 'collection'}
              <button
                type="button"
                class="quiet-button"
                data-testid="compile-web-copy"
                disabled={webCopyUnsupported}
                title={webCopyUnsupported ? t('webCopy.collectionUnsupported') : undefined}
                onclick={() => {
                  if (preset.scope.kind === 'collection') return;
                  const targetScope =
                    preset.scope.kind === 'folder'
                      ? { kind: 'folder' as const, id: preset.scope.id }
                      : { kind: 'folder' as const, id: binder.tree!.manuscript.id };
                  onclose();
                  editorialModals.openWebCopy(targetScope);
                }}
              >
                {t('webCopy.openAction')}
              </button>
            {/if}
          </div>
        {/if}
        <button
          class="btn-action run"
          data-testid="compile-run"
          disabled={compile.running || compile.coverBusy || !preset || compile.nothing || (USES.cover(format) && compile.seriesNumberInvalid)}
          aria-describedby={[
            compile.nothing ? `${uid}-nothing` : null,
            compile.error ? `${uid}-error` : null,
            USES.cover(format) && compile.seriesNumberInvalid ? `${uid}-series-num-err` : null,
          ]
            .filter(Boolean)
            .join(' ') || undefined}
          onclick={() => void compile.run()}>{t('compile.run')}</button
        >
      </div>
    </footer>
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
    padding: 14px 22px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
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
    padding: 0 22px 8px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .config {
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  .config:disabled .choice,
  .config:disabled .text,
  .config:disabled :global(.select) {
    opacity: 0.55;
    cursor: default;
  }
  .x {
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
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .x:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .group {
    border: 0;
    border-top: 1px solid var(--line-soft);
    margin: 0;
    padding: 8px 0 2px;
    min-width: 0;
  }
  .group.first {
    border-top: 0;
  }
  .group h3,
  legend.caps {
    margin: 0 0 7px;
    padding: 0;
    font-weight: 400;
  }
  fieldset {
    border: 0;
    margin: 0 0 8px;
    padding: 0;
    min-width: 0;
  }
  legend:not(.caps),
  .field label {
    padding: 0;
    margin-bottom: 5px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 2px 0;
    color: var(--ink-2);
    cursor: pointer;
    transition: color 0.15s;
  }
  .choice-lbl {
    display: inline-grid;
  }
  .choice-lbl::after {
    content: attr(data-label);
    font-weight: 500;
    height: 0;
    overflow: hidden;
    visibility: hidden;
    pointer-events: none;
  }
  .choice:hover,
  .choice:has(input:checked) {
    color: var(--ink);
  }
  .choice:has(input[type='radio']:checked) {
    font-weight: 500;
  }
  .choice.check {
    margin-bottom: 6px;
    color: var(--ink);
  }
  .choices.grid {
    display: grid;
    grid-template-columns: auto 1fr;
    column-gap: 22px;
  }
  .choices.row {
    display: flex;
    flex-wrap: wrap;
    column-gap: 22px;
  }
  .choices.checks {
    margin-bottom: 10px;
  }
  .choices.checks.has-note {
    margin-bottom: 3px;
  }
  .choices.checks .choice.check {
    margin-bottom: 0;
  }
  .choice input {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    flex: none;
    margin: 0;
    width: 14px;
    height: 14px;
    border: 1px solid var(--ink-3);
    background: var(--bg);
    cursor: inherit;
    transition:
      background-color 0.15s,
      border-color 0.15s;
  }
  .choice input[type='checkbox'] {
    border-radius: 3px;
  }
  .choice input[type='radio'] {
    border-radius: 999px;
  }
  .choice:hover input:not(:checked) {
    border-color: var(--ink-2);
  }
  .choice input[type='checkbox']:checked {
    background: var(--akari);
    border-color: var(--akari);
  }
  .choice input[type='checkbox']:checked::after {
    content: '';
    position: absolute;
    left: 3px;
    top: 2px;
    width: 6.5px;
    height: 3.5px;
    border-left: 1.7px solid var(--bg);
    border-bottom: 1.7px solid var(--bg);
    transform: rotate(-45deg);
  }
  .choice input[type='radio']:checked {
    border-color: var(--akari);
  }
  .choice input[type='radio']:checked::after {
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
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 8px;
  }
  .field-note {
    margin: 5px 0 0;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .docx-anchor-note {
    margin: 0 0 6px;
    font-size: 11.5px;
    line-height: 1.3;
  }
  .text {
    width: 100%;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid color-mix(in srgb, var(--ink-3) 72%, var(--bg-drawer));
    border-radius: 4px;
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .text::placeholder {
    color: var(--ink-3);
  }
  .text:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 0;
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .sheet :global(.select:not(:focus-visible)) {
    border-color: color-mix(in srgb, var(--ink-3) 72%, var(--bg-drawer));
  }
  .count {
    margin: 5px 0 10px;
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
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
  .note {
    margin: -8px 0 14px;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .note.warn {
    margin: -2px 0 12px;
    border-left: 2px solid var(--akari);
    padding-left: 8px;
  }
  .foot .note {
    margin: 0;
  }
  .error {
    margin: 0;
    font-size: 13px;
    line-height: 1.45;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  .progress-wrap {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .job-meta {
    margin: 0;
    font-size: 12px;
    font-weight: 500;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    position: relative;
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
    font-size: 12px;
    color: var(--ink-2);
  }
  .run {
    align-self: flex-end;
  }
  .comic-chapter {
    margin: 0;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .comic-actions {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .comic-btn {
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    color: var(--ink);
    font-size: 13px;
    text-align: left;
    transition: border-color 0.15s, background 0.15s;
  }
  .comic-btn:hover {
    border-color: var(--ink-3);
    background: var(--bg-hover);
  }
  .comic-btn.primary {
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    color: var(--ink);
  }
  .comic-btn.primary:hover {
    border-color: var(--akari);
  }
  .comic-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .studio-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    margin: 8px 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
  }
  .studio-copy {
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .studio-copy strong {
    color: var(--ink);
    font-weight: 600;
  }
  .studio-actions,
  .studio-launch,
  .foot-actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: 8px;
    width: 100%;
  }
  .quick-tools {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-right: auto;
  }
  .studio-launch {
    margin: 6px 0 4px;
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
      width: 42% !important;
      margin-inline: auto;
      animation: none;
    }
  }
</style>
