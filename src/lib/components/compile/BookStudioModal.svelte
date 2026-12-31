<script lang="ts">
  import type { PDFDocumentProxy, RenderTask } from 'pdfjs-dist';
  import { onDestroy, tick, untrack } from 'svelte';
  import {
    defaultStudioInterior,
    interiorForPreset,
    PDF_PAGE_SIZES,
    STUDIO_PRESETS,
  } from '../../compile/studioPresets';
  import { t, type MessageKey } from '../../i18n';
  import {
    ipc,
    type ChapterAlign,
    type ChapterStart,
    type CompilePreset,
    type HeaderStyle,
    type InteriorPreset,
    type PageNumberPos,
    type PageSize,
    type PdfInterior,
    type SceneBreakStyle,
  } from '../../ipc';
  import { closePdf, drawPage, fitZoom, openPdf, pageSizes, type PageSize as PdfDims } from '../../research/pdf';
  import { BUNDLED_FONT, compile } from '../../stores/compile.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  const uid = $props.id();
  let dialog = $state<HTMLElement | null>(null);
  let stageEl = $state<HTMLElement | null>(null);
  let leftCanvas = $state<HTMLCanvasElement | null>(null);
  let rightCanvas = $state<HTMLCanvasElement | null>(null);

  let draft = $state<CompilePreset | null>(null);
  let spread = $state(true);
  let pageIndex = $state(1);
  let totalPages = $state(0);
  let truncated = $state(false);
  let loading = $state(false);
  let saving = $state(false);
  let previewError = $state<string | null>(null);
  let saveError = $state<string | null>(null);
  let statusAnnouncement = $state('');

  let pdfDoc: PDFDocumentProxy | null = null;
  let dims: PdfDims[] = [];
  let activeTasks: RenderTask[] = [];
  let debounceTimer: ReturnType<typeof setTimeout> | null = null;
  let reqGen = 0;
  let renderGen = 0;

  const busy = $derived(saving || compile.running);

  function clampNum(raw: string, min: number, max: number, fallback: number): number {
    if (raw.trim() === '') return fallback;
    const n = Number(raw);
    if (!Number.isFinite(n)) return fallback;
    return Math.min(max, Math.max(min, n));
  }

  function stripCmdPrefix(e: unknown): string {
    const msg = e instanceof Error ? e.message : String(e);
    return msg.replace(/^[a-z0-9_]+:\s*/i, '');
  }

  function spreadPair(p: number): [number | null, number | null] {
    if (!spread) return [p, null];
    if (p <= 1) return [null, 1];
    const left = p % 2 === 0 ? p : p - 1;
    const right = left + 1 <= totalPages ? left + 1 : null;
    return [left, right];
  }

  const pagePair = $derived(spreadPair(pageIndex));
  const atStart = $derived(pageIndex <= 1);
  const atEnd = $derived.by(() => {
    if (totalPages <= 1) return true;
    if (!spread) return pageIndex >= totalPages;
    if (pageIndex <= 1) return totalPages <= 1;
    const left = pageIndex % 2 === 0 ? pageIndex : pageIndex - 1;
    return left + 2 > totalPages;
  });
  const counterLabel = $derived.by(() => {
    if (totalPages <= 0) return '—';
    const [l, r] = pagePair;
    if (spread && l && r) return t('bookStudio.pagesOf', { left: l, right: r, total: totalPages });
    return t('bookStudio.pageOf', { current: l ?? r ?? 1, total: totalPages });
  });

  const PAGE_KEYS: Record<PageSize, MessageKey> = {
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

  const fontOptions = $derived.by(() => {
    const installed = compile.fonts ?? [];
    const list = [...new Set([BUNDLED_FONT, ...installed])];
    return list.map((f) => ({ value: f, label: f }));
  });

  function cancelTasks() {
    for (const task of activeTasks) {
      try {
        task.cancel();
      } catch {
      }
    }
    activeTasks = [];
  }

  function zeroCanvas(c: HTMLCanvasElement | null) {
    if (!c) return;
    c.width = 0;
    c.height = 0;
  }

  function cleanupPdf() {
    reqGen += 1;
    renderGen += 1;
    if (debounceTimer) {
      clearTimeout(debounceTimer);
      debounceTimer = null;
    }
    cancelTasks();
    if (pdfDoc) {
      const old = pdfDoc;
      pdfDoc = null;
      void closePdf(old);
    }
    dims = [];
    zeroCanvas(leftCanvas);
    zeroCanvas(rightCanvas);
  }

  function decodeBase64(b64: string): Uint8Array {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  function computeStageZoom(stage: HTMLElement, pageDims: PdfDims[], isSpread: boolean): number | null {
    if (stage.clientWidth <= 0 || stage.clientHeight <= 0) return null;
    const colW = Math.max(120, stage.clientWidth - 32);
    const colH = Math.max(120, stage.clientHeight - 40);
    const maxPageW = isSpread ? Math.max(100, (colW - 16) / 2) : colW;
    const maxPageH = Math.max(...pageDims.map((d) => d.height), 1);
    const heightZoom = Math.max(10, Math.floor((colH / maxPageH) * 100));
    return Math.min(fitZoom(pageDims, maxPageW), heightZoom);
  }

  async function renderVisiblePages(doc: PDFDocumentProxy, pageDims: PdfDims[], myGen: number) {
    const myRender = ++renderGen;
    if (!stageEl || myGen !== reqGen) return;
    const zoom = computeStageZoom(stageEl, pageDims, spread);
    if (zoom === null) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);

    const [leftNum, rightNum] = spreadPair(pageIndex);
    const targets: [number | null, HTMLCanvasElement | null][] = spread
      ? [
          [leftNum, leftCanvas],
          [rightNum, rightCanvas],
        ]
      : [[leftNum, leftCanvas]];

    cancelTasks();
    for (const [num, dest] of targets) {
      if (!dest) continue;
      if (num === null || num < 1 || num > doc.numPages) {
        zeroCanvas(dest);
        dest.style.width = '';
        dest.style.height = '';
        continue;
      }
      const page = await doc.getPage(num);
      if (myGen !== reqGen || myRender !== renderGen) return;
      const off = document.createElement('canvas');
      const task = drawPage(page, off, zoom / 100, dpr);
      activeTasks.push(task);
      try {
        await task.promise;
      } catch {
        zeroCanvas(off);
        continue;
      }
      if (myGen !== reqGen || myRender !== renderGen) {
        zeroCanvas(off);
        return;
      }
      dest.width = off.width;
      dest.height = off.height;
      dest.style.width = `${Math.round(off.width / dpr)}px`;
      dest.style.height = `${Math.round(off.height / dpr)}px`;
      const ctx = dest.getContext('2d');
      ctx?.drawImage(off, 0, 0);
      zeroCanvas(off);
    }
    if (!spread) zeroCanvas(rightCanvas);
  }

  async function runPreview(snap: CompilePreset) {
    const myGen = ++reqGen;
    const originSession = project.session;
    loading = true;
    previewError = null;
    try {
      const res = await ipc.compilePdfPreview(snap, 24);
      if (myGen !== reqGen || project.session !== originSession || !open) return;
      if (res.superseded) return;
      const bytes = decodeBase64(res.pdf_base64);
      const nextDoc = await openPdf(bytes);
      if (myGen !== reqGen || project.session !== originSession || !open) {
        void closePdf(nextDoc);
        return;
      }
      const nextDims = await pageSizes(nextDoc);
      if (myGen !== reqGen || project.session !== originSession || !open) {
        void closePdf(nextDoc);
        return;
      }
      const prevDoc = pdfDoc;
      pdfDoc = nextDoc;
      dims = nextDims;
      totalPages = nextDoc.numPages;
      truncated = res.truncated;
      if (pageIndex > totalPages) pageIndex = 1;
      try {
        await renderVisiblePages(nextDoc, nextDims, myGen);
      } finally {
        if (prevDoc) void closePdf(prevDoc);
      }
      statusAnnouncement = t('bookStudio.previewReady', { pages: totalPages });
    } catch (e) {
      if (myGen !== reqGen) return;
      previewError = stripCmdPrefix(e);
    } finally {
      if (myGen === reqGen) loading = false;
    }
  }

  function schedulePreview(immediate = false) {
    if (!draft) return;
    const snap = structuredClone($state.snapshot(draft));
    if (debounceTimer) clearTimeout(debounceTimer);
    if (immediate) {
      debounceTimer = null;
      void runPreview(snap);
    } else {
      debounceTimer = setTimeout(() => {
        debounceTimer = null;
        void runPreview(snap);
      }, 280);
    }
  }

  $effect(() => {
    void project.session;
    if (!open) {
      untrack(() => {
        draft = null;
        previewError = null;
        saveError = null;
        cleanupPdf();
      });
      return;
    }
    untrack(() => {
      const base = compile.drafts?.pdf;
      if (!base) {
        onclose();
        return;
      }
      const cloned = structuredClone($state.snapshot(base));
      if (!cloned.interior) {
        cloned.interior = defaultStudioInterior();
        if (project.info?.lang === 'id' && cloned.page === 'a5') {
          cloned.page = 'id_14x20';
        }
      }
      draft = cloned;
      pageIndex = 1;
      previewError = null;
      saveError = null;
      void tick().then(() => {
        if (!open) return;
        (sheetTabbables(dialog)[0] ?? dialog)?.focus();
        schedulePreview(true);
      });
    });
    return () => {
      untrack(() => {
        draft = null;
        cleanupPdf();
      });
    };
  });

  $effect(() => {
    const el = open ? stageEl : null;
    if (!el || typeof ResizeObserver === 'undefined') return;
    let lastW = el.clientWidth;
    let lastH = el.clientHeight;
    let raf = 0;
    const ro = new ResizeObserver(() => {
      const w = el.clientWidth;
      const h = el.clientHeight;
      if (w <= 0 || h <= 0 || (w === lastW && h === lastH)) return;
      lastW = w;
      lastH = h;
      if (raf) cancelAnimationFrame(raf);
      raf = requestAnimationFrame(() => {
        raf = 0;
        if (open && pdfDoc && dims.length > 0) void renderVisiblePages(pdfDoc, dims, reqGen);
      });
    });
    ro.observe(el);
    return () => {
      if (raf) cancelAnimationFrame(raf);
      ro.disconnect();
    };
  });

  onDestroy(() => cleanupPdf());

  function updateInterior(patch: Partial<PdfInterior>, keepPreset = false) {
    if (!draft?.interior) return;
    draft = {
      ...draft,
      interior: {
        ...draft.interior,
        ...patch,
        preset: keepPreset ? (patch.preset ?? draft.interior.preset) : 'custom',
      },
    };
    schedulePreview();
  }

  function pickPreset(id: Exclude<InteriorPreset, 'custom'>) {
    if (!draft) return;
    draft = { ...draft, interior: interiorForPreset(id) };
    schedulePreview();
  }

  function setPage(p: PageSize) {
    if (!draft) return;
    draft = { ...draft, page: p };
    schedulePreview();
  }

  function setFont(font: string) {
    if (!draft) return;
    draft = { ...draft, font };
    schedulePreview();
  }

  function stepPage(delta: number) {
    if (totalPages <= 0) return;
    let next = pageIndex;
    if (!spread) {
      next = Math.max(1, Math.min(totalPages, pageIndex + delta));
    } else if (delta > 0) {
      next = pageIndex <= 1 ? Math.min(totalPages, 2) : Math.min(totalPages, (pageIndex % 2 === 0 ? pageIndex : pageIndex - 1) + 2);
    } else {
      next = pageIndex <= 2 ? 1 : (pageIndex % 2 === 0 ? pageIndex : pageIndex - 1) - 2;
    }
    if (next === pageIndex) return;
    pageIndex = next;
    if (pdfDoc) void renderVisiblePages(pdfDoc, dims, reqGen);
  }

  function toggleSpread(next: boolean) {
    if (spread === next) return;
    spread = next;
    if (next && pageIndex > 1 && pageIndex % 2 === 1) pageIndex -= 1;
    void tick().then(() => {
      if (pdfDoc) void renderVisiblePages(pdfDoc, dims, reqGen);
    });
  }

  async function saveAndClose() {
    if (!draft || busy) return;
    saving = true;
    saveError = null;
    const ok = await compile.savePdfPreset(structuredClone($state.snapshot(draft)));
    saving = false;
    if (!ok) {
      saveError = t('bookStudio.saveError');
      return;
    }
    onclose();
  }

  async function exportNow() {
    if (!draft || busy || compile.nothing) return;
    saving = true;
    saveError = null;
    try {
      const ok = await compile.savePdfPreset(structuredClone($state.snapshot(draft)));
      if (!ok) {
        saveError = t('bookStudio.saveError');
        return;
      }
      const ran = await compile.run();
      if (ran) {
        onclose();
        ui.compileOpen = false;
      } else if (compile.error) {
        saveError = compile.error;
      }
    } finally {
      saving = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape' && !busy) {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key === 'Tab') trapSheetTab(e, dialog, sheetTabbables(dialog));
  }
</script>

{#if open && draft && draft.interior}
  {@const interior = draft.interior}
  <div class="scrim" role="presentation" onclick={() => !busy && onclose()}></div>
  <div
    class="studio"
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-chrome="sheet"
    data-testid="book-studio-modal"
    bind:this={dialog}
    {onkeydown}
  >
    <header class="head">
      <div>
        <h2 id="{uid}-title">{t('bookStudio.title')}</h2>
        <p class="sub">{t('bookStudio.subtitle')}</p>
      </div>
      <button type="button" class="x" aria-label={t('bookStudio.close')} data-testid="book-studio-close" disabled={busy} onclick={onclose}>
        <Icon name="close" size={14} />
      </button>
    </header>

    <div class="workspace">
      <aside class="controls">
        <div class="section">
          <span class="label-caps" id="{uid}-presets-l">{t('bookStudio.presets')}</span>
          <div class="presets" role="radiogroup" aria-labelledby="{uid}-presets-l">
            {#each STUDIO_PRESETS as p (p.id)}
              <label class="preset-card" class:active={interior.preset === p.id}>
                <input
                  type="radio"
                  name="{uid}-preset"
                  value={p.id}
                  checked={interior.preset === p.id}
                  data-testid={`book-studio-preset-${p.id}`}
                  onchange={() => pickPreset(p.id)}
                />
                <span>{t(`bookStudio.preset.${p.id}` as MessageKey)}</span>
              </label>
            {/each}
          </div>
        </div>

        <div class="section">
          <label for="{uid}-trim" id="{uid}-trim-l">{t('compile.page')}</label>
          <Select
            id="{uid}-trim"
            testid="book-studio-trim"
            labelledby="{uid}-trim-l"
            value={draft.page}
            options={PDF_PAGE_SIZES.map((p) => ({ value: p, label: t(PAGE_KEYS[p]) }))}
            onchange={(v) => setPage(v as PageSize)}
          />
          <label for="{uid}-font" id="{uid}-font-l">{t('compile.font')}</label>
          <Select
            id="{uid}-font"
            testid="book-studio-font"
            labelledby="{uid}-font-l"
            value={draft.font}
            options={fontOptions}
            onchange={setFont}
          />
        </div>

        <div class="section grid2">
          <label class="num-field">
            <span>{t('bookStudio.fontSize')}</span>
            <input
              type="number"
              min={8.5}
              max={14}
              step={0.5}
              value={interior.font_size_tenths / 10}
              onchange={(e) => {
                const v = clampNum(e.currentTarget.value, 8.5, 14, interior.font_size_tenths / 10);
                e.currentTarget.value = String(v);
                updateInterior({ font_size_tenths: Math.round(v * 10) });
              }}
            />
          </label>
          <label class="num-field">
            <span>{t('bookStudio.leading')}</span>
            <input
              type="number"
              min={115}
              max={180}
              step={5}
              value={interior.leading_pct}
              onchange={(e) => {
                const v = Math.round(clampNum(e.currentTarget.value, 115, 180, interior.leading_pct));
                e.currentTarget.value = String(v);
                updateInterior({ leading_pct: v });
              }}
            />
          </label>
        </div>

        <div class="section">
          <label class="check-row">
            <input
              type="checkbox"
              checked={interior.mirrored_margins}
              onchange={(e) => updateInterior({ mirrored_margins: e.currentTarget.checked })}
            />
            <span>{t('bookStudio.mirroredMargins')}</span>
          </label>
          <div class="grid2">
            <label class="num-field">
              <span>{t('bookStudio.insideMm')}</span>
              <input
                type="number"
                min={10}
                max={35}
                disabled={!interior.mirrored_margins}
                value={interior.inside_mm}
                onchange={(e) => {
                  const v = Math.round(clampNum(e.currentTarget.value, 10, 35, interior.inside_mm));
                  e.currentTarget.value = String(v);
                  updateInterior({ inside_mm: v });
                }}
              />
            </label>
            <label class="num-field">
              <span>{interior.mirrored_margins ? t('bookStudio.outsideMm') : t('bookStudio.sideMm')}</span>
              <input
                type="number"
                min={10}
                max={30}
                value={interior.outside_mm}
                onchange={(e) => {
                  const v = Math.round(clampNum(e.currentTarget.value, 10, 30, interior.outside_mm));
                  e.currentTarget.value = String(v);
                  updateInterior({ outside_mm: v });
                }}
              />
            </label>
            <label class="num-field">
              <span>{t('bookStudio.topMm')}</span>
              <input
                type="number"
                min={12}
                max={35}
                value={interior.top_mm}
                onchange={(e) => {
                  const v = Math.round(clampNum(e.currentTarget.value, 12, 35, interior.top_mm));
                  e.currentTarget.value = String(v);
                  updateInterior({ top_mm: v });
                }}
              />
            </label>
            <label class="num-field">
              <span>{t('bookStudio.bottomMm')}</span>
              <input
                type="number"
                min={14}
                max={35}
                value={interior.bottom_mm}
                onchange={(e) => {
                  const v = Math.round(clampNum(e.currentTarget.value, 14, 35, interior.bottom_mm));
                  e.currentTarget.value = String(v);
                  updateInterior({ bottom_mm: v });
                }}
              />
            </label>
          </div>
        </div>

        <div class="section">
          <span class="field-lbl" id="{uid}-calign-l">{t('bookStudio.chapterAlign')}</span>
          <Select
            labelledby="{uid}-calign-l"
            value={interior.chapter_align}
            options={[
              { value: 'center', label: t('bookStudio.alignCenter') },
              { value: 'left', label: t('bookStudio.alignLeft') },
            ]}
            onchange={(v) => updateInterior({ chapter_align: v as ChapterAlign })}
          />
          <span class="field-lbl" id="{uid}-cstart-l">{t('bookStudio.chapterStart')}</span>
          <Select
            labelledby="{uid}-cstart-l"
            value={interior.chapter_start}
            options={[
              { value: 'recto', label: t('bookStudio.startRecto') },
              { value: 'any', label: t('bookStudio.startAny') },
            ]}
            onchange={(v) => updateInterior({ chapter_start: v as ChapterStart })}
          />
          <span class="field-lbl" id="{uid}-hstyle-l">{t('bookStudio.headerStyle')}</span>
          <Select
            labelledby="{uid}-hstyle-l"
            value={interior.header_style}
            options={[
              { value: 'book_and_chapter', label: t('bookStudio.headerBookChapter') },
              { value: 'title_only', label: t('bookStudio.headerTitleOnly') },
              { value: 'author_and_title', label: t('bookStudio.headerAuthorTitle') },
              { value: 'none', label: t('bookStudio.headerNone') },
            ]}
            onchange={(v) => updateInterior({ header_style: v as HeaderStyle })}
          />
          <span class="field-lbl" id="{uid}-pnum-l">{t('bookStudio.pageNumberPos')}</span>
          <Select
            labelledby="{uid}-pnum-l"
            value={interior.page_number_pos}
            options={[
              { value: 'bottom_outer', label: t('bookStudio.numBottomOuter') },
              { value: 'bottom_center', label: t('bookStudio.numBottomCenter') },
              { value: 'top_outer', label: t('bookStudio.numTopOuter') },
              { value: 'none', label: t('bookStudio.numNone') },
            ]}
            onchange={(v) => updateInterior({ page_number_pos: v as PageNumberPos })}
          />
          <span class="field-lbl" id="{uid}-sbrk-l">{t('bookStudio.sceneBreak')}</span>
          <Select
            labelledby="{uid}-sbrk-l"
            value={interior.scene_break}
            options={[
              { value: 'asterism', label: '⁂' },
              { value: 'stars', label: '* * *' },
              { value: 'fleuron', label: '❧' },
              { value: 'rule', label: t('bookStudio.breakRule') },
              { value: 'blank', label: t('bookStudio.breakBlank') },
            ]}
            onchange={(v) => updateInterior({ scene_break: v as SceneBreakStyle })}
          />
          <label class="check-row">
            <input type="checkbox" checked={interior.large_initial} onchange={(e) => updateInterior({ large_initial: e.currentTarget.checked })} />
            <span>{t('bookStudio.largeInitial')}</span>
          </label>
          <label class="check-row">
            <input type="checkbox" checked={interior.widow_orphan} onchange={(e) => updateInterior({ widow_orphan: e.currentTarget.checked })} />
            <span>{t('bookStudio.widowOrphan')}</span>
          </label>
        </div>
      </aside>

      <section class="preview-pane">
        <div class="preview-bar">
          <div class="view-modes">
            <button type="button" class="quiet-button" aria-pressed={!spread} data-testid="book-studio-single" onclick={() => toggleSpread(false)}>
              {t('bookStudio.singlePage')}
            </button>
            <button type="button" class="quiet-button" aria-pressed={spread} data-testid="book-studio-spread" onclick={() => toggleSpread(true)}>
              {t('bookStudio.bookSpread')}
            </button>
          </div>
          <div class="pager">
            <button type="button" class="quiet-button" aria-label={t('bookStudio.prevPage')} disabled={atStart} onclick={() => stepPage(-1)}>‹</button>
            <span data-testid="book-studio-page-counter">{counterLabel}</span>
            <button type="button" class="quiet-button" aria-label={t('bookStudio.nextPage')} disabled={atEnd} onclick={() => stepPage(1)}>›</button>
          </div>
          {#if loading}
            <span class="status">{t('bookStudio.updating')}</span>
          {:else if previewError && totalPages > 0}
            <span class="status">{t('bookStudio.previewOutdated')}</span>
          {:else if truncated}
            <span class="status">{t('bookStudio.previewSampleOpening', { shown: totalPages })}</span>
          {/if}
        </div>
        <span class="sr-only" aria-live="polite">{statusAnnouncement}</span>
        <div class="stage" bind:this={stageEl} data-testid="book-studio-stage">
          <div class="spread" class:two={spread}>
            <canvas
              bind:this={leftCanvas}
              data-testid="book-studio-canvas-left"
              aria-label={pagePair[0] ? t('bookStudio.pageOf', { current: pagePair[0], total: Math.max(1, totalPages) }) : t('bookStudio.blankVerso')}
            ></canvas>
            {#if spread}
              <canvas
                bind:this={rightCanvas}
                data-testid="book-studio-canvas-right"
                aria-label={pagePair[1] ? t('bookStudio.pageOf', { current: pagePair[1], total: Math.max(1, totalPages) }) : t('bookStudio.blankRecto')}
              ></canvas>
            {/if}
          </div>
        </div>
      </section>
    </div>

    <footer class="foot">
      {#if saveError || previewError}
        <p class="err" role="alert" data-testid="book-studio-error">{saveError ?? previewError}</p>
      {:else if compile.nothing}
        <p class="status" data-testid="book-studio-nothing">{t('compile.nothing')}</p>
      {/if}
      <div class="foot-actions">
        <button type="button" class="quiet-button" data-testid="book-studio-cancel" disabled={busy} onclick={onclose}>
          {t('bookStudio.cancel')}
        </button>
        <button type="button" class="quiet-button" data-testid="book-studio-done" disabled={busy} onclick={() => void saveAndClose()}>
          {t('bookStudio.done')}
        </button>
        <button type="button" class="btn-action" data-testid="book-studio-export" disabled={busy || compile.nothing} onclick={() => void exportNow()}>
          {t('bookStudio.exportPdf')}
        </button>
      </div>
    </footer>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 70;
    background: color-mix(in srgb, var(--bg) 52%, transparent);
  }
  .studio {
    position: fixed;
    inset: 20px;
    z-index: 71;
    display: flex;
    flex-direction: column;
    border-radius: var(--radius-sheet);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
    box-shadow: 0 24px 64px -24px var(--shadow);
    overflow: hidden;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 20px;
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
    margin: 2px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .x {
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .workspace {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 310px 1fr;
  }
  .controls {
    overflow: auto;
    padding: 14px 16px;
    border-right: 1px solid var(--line-soft);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .field-lbl {
    font-size: 12px;
    color: var(--ink-2);
  }
  .presets {
    display: grid;
    grid-template-columns: repeat(2, 1fr);
    gap: 6px;
  }
  .preset-card {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg-raise);
    font-size: 13px;
    cursor: pointer;
  }
  .preset-card.active {
    border-color: var(--akari);
  }
  .grid2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .num-field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .num-field input {
    width: 100%;
    padding: 5px 8px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--bg);
    color: var(--ink);
  }
  .preset-card input,
  .check-row input {
    accent-color: var(--akari);
  }
  .check-row {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .preview-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    background: var(--bg-raise);
  }
  .preview-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 16px;
    border-bottom: 1px solid var(--line-soft);
    background: var(--bg);
  }
  .view-modes {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line-soft);
    background: var(--bg-raise);
    font-size: 13px;
  }
  .view-modes button {
    padding: 4px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--ink-2);
    font-size: 12px;
    cursor: pointer;
  }
  .view-modes button:hover {
    color: var(--ink);
  }
  .view-modes button[aria-pressed='true'] {
    background: var(--bg);
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
  }
  .pager {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .pager button {
    min-width: 28px;
    min-height: 28px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line-soft);
    background: transparent;
    color: var(--ink-2);
    cursor: pointer;
  }
  .pager button:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .pager button:disabled {
    opacity: 0.4;
    cursor: default;
  }
  .status {
    font-size: 12px;
    color: var(--ink-3);
  }
  .stage {
    flex: 1;
    min-height: 0;
    overflow: auto;
    display: flex;
    justify-content: safe center;
    align-items: safe center;
    padding: 20px 16px;
  }
  .spread {
    display: flex;
    gap: 16px;
    align-items: center;
  }
  .spread canvas {
    background: var(--bg);
    box-shadow: 0 24px 64px -24px var(--shadow);
    border-radius: var(--radius-card);
  }
  .foot {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 12px 20px;
    border-top: 1px solid var(--line-soft);
  }
  .foot-actions {
    margin-left: auto;
    display: flex;
    gap: 10px;
  }
  .err {
    margin: 0;
    font-size: 13px;
    color: var(--shu);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
