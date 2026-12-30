<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { t } from '../../i18n';
  import type { SearchHit, SearchResults } from '../../ipc';
  import { binder } from '../../stores/binder.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { listMove } from '../../stores/history';
  import { clipAfter, clipBefore, search } from '../../stores/search.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';

  let { onclose, onescape }: { onclose: () => void; onescape: () => void } = $props();

  const uid = $props.id();
  let input = $state<HTMLInputElement>();
  let resultsEl = $state<HTMLElement>();
  let confirmEl = $state<HTMLButtonElement>();
  let stop = $state<string | null>(null);
  let opened = $state.raw<{ key: string; results: SearchResults | null; jumpToken: number } | null>(null);

  const results = $derived(search.results);
  const showReplace = $derived(search.replaceMode && !!results?.total);
  const keys = $derived(results ? results.docs.flatMap((d) => d.hits.map((h) => hitKey(d.id, h))) : []);
  const current = $derived(stop && keys.includes(stop) ? stop : (keys[0] ?? null));
  const activeHit = $derived(
    opened && opened.results === results && opened.jumpToken === search.jumpToken && keys.includes(opened.key) ? opened.key : null,
  );
  const folder = $derived.by(() => {
    const id = binder.selectedId;
    const at = id ? binder.find(id) : null;
    return at && at.node.kind === 'folder' && !at.inTrash && at.parent ? at.node : null;
  });
  const scopeFolder = $derived(search.scope.startsWith('folder:') ? binder.find(search.scope.slice(7))?.node : null);
  const folders = $derived([folder, scopeFolder].filter((f, i, all) => f && all.findIndex((x) => x?.id === f.id) === i));
  const scopeOptions = $derived([
    { value: 'manuscript', label: t('binder.manuscript') },
    ...folders.map((f) => ({ value: `folder:${f!.id}`, label: t('search.scopeFolder', { title: f!.title }) })),
    ...collections.list.map((c) => ({ value: `collection:${c.id}`, label: t('search.scopeCollection', { name: c.name }) })),
  ]);
  const errorLine = $derived.by(() => {
    if (!search.error) return '';
    return (search.error.trim().split('\n').pop() ?? '')
      .replace(/^error:\s*/i, '')
      .replace(/^Invalid regular expression:\s*\/.*\/[a-z]*:\s*/i, '')
      .trim();
  });

  function hitKey(doc: string, h: SearchHit): string {
    return `${doc}:${h.field}:${h.start}:${h.end}`;
  }

  $effect(() => {
    if (!search.focusSeq) return;
    untrack(async () => {
      await tick();
      input?.focus();
      input?.select();
    });
  });

  function changed() {
    search.schedule();
  }

  function replaceMode() {
    if (search.replaceMode) return;
    search.replaceMode = true;
    if (search.text) search.schedule();
  }

  async function openHit(docId: string, hit: SearchHit) {
    const jumpToken = search.beginJump();
    const h = await search.fresh(docId, hit, jumpToken);
    if (!h || !search.isJumpCurrent(jumpToken)) return;
    const key = hitKey(docId, h);
    stop = key;
    opened = { key, results: search.results, jumpToken };
    if (ui.narrowContentsOpen) {
      ui.closeNarrowContents();
      search.hide();
    }
    if (ui.view !== 'write') ui.view = 'write';
    await tick();
    if (!search.isJumpCurrent(jumpToken)) return;
    if (h.field === 'body') {
      await editorSession.select(docId, h.start, h.end, {
        origin: 'search',
        shouldApply: () => search.isJumpCurrent(jumpToken),
      });
      if (search.isJumpCurrent(jumpToken) && editorSession.activeId === docId) binder.selectedId = docId;
      return;
    }
    await editorSession.open(docId, { shouldApply: () => search.isJumpCurrent(jumpToken) });
    if (!search.isJumpCurrent(jumpToken) || editorSession.activeId !== docId) return;
    binder.selectedId = docId;
    ui.fieldReveal = { id: docId, field: h.field === 'title' ? 'title' : 'synopsis', start: h.start, end: h.end, seq: (ui.fieldReveal?.seq ?? 0) + 1 };
  }

  async function onResultsKey(e: KeyboardEvent) {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (!(e.target instanceof HTMLElement) || !e.target.matches('[data-testid="search-hit"]')) return;
    const i = current ? keys.indexOf(current) : 0;
    const next = listMove(e.key, i, keys.length);
    if (next === null) return;
    e.preventDefault();
    stop = keys[next];
    await tick();
    resultsEl?.querySelector<HTMLElement>(`[data-key="${CSS.escape(keys[next])}"]`)?.focus();
  }

  async function onInputKey(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      await search.run();
    } else if (e.key === 'ArrowDown' && keys.length) {
      e.preventDefault();
      stop = current;
      await tick();
      resultsEl?.querySelector<HTMLElement>(`[data-key="${CSS.escape(current!)}"]`)?.focus();
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape' || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    if (search.confirming) {
      search.confirming = false;
      return;
    }
    onescape();
  }

  async function askAll() {
    search.confirming = true;
    await tick();
    confirmEl?.focus();
  }

  async function replaceAll() {
    search.confirming = false;
    await search.replace(null);
    await tick();
    input?.focus();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc hands the keys back to the editor) -->
<section class="search" role="search" aria-labelledby="{uid}-h" data-testid="search-panel" {onkeydown}>
  <header class="head">
    <h2 id="{uid}-h">{t('search.title')}</h2>
    <button class="x" title={t('search.backToContents')} aria-label={t('search.backToContents')} data-testid="search-close" onclick={onclose}>
      <Icon name="close" size={12} />
    </button>
  </header>

  <div class="box">
    <div class="line">
      <Icon name="search" size={13} />
      <input
        type="text"
        bind:this={input}
        bind:value={search.text}
        placeholder={t('search.find')}
        aria-label={t('search.find')}
        aria-invalid={search.error ? 'true' : undefined}
        aria-describedby={search.error ? `${uid}-err` : `${uid}-sum`}
        spellcheck="false"
        autocomplete="off"
        data-testid="search-input"
        oninput={changed}
        onkeydown={(e) => void onInputKey(e)}
      />
      <div class="toggles">
        <button class="tg" aria-pressed={search.regex} title={t('search.regex')} aria-label={t('search.regex')} data-testid="search-regex" onclick={() => ((search.regex = !search.regex), changed())}>
          <span class="glyph" aria-hidden="true" data-glyph={t('search.regexGlyph')}></span>
        </button>
        <button class="tg" aria-pressed={search.matchCase} title={t('search.case')} aria-label={t('search.case')} data-testid="search-case" onclick={() => ((search.matchCase = !search.matchCase), changed())}>
          <span class="glyph" aria-hidden="true" data-glyph={t('search.caseGlyph')}></span>
        </button>
        <button class="tg" aria-pressed={search.wholeWord} title={t('search.word')} aria-label={t('search.word')} data-testid="search-word" onclick={() => ((search.wholeWord = !search.wholeWord), changed())}>
          <span class="glyph" aria-hidden="true" data-glyph={t('search.wordGlyph')}></span>
        </button>
      </div>
    </div>
    {#if search.error}
      <p class="err" id="{uid}-err" role="alert" data-testid="search-error">{t('search.badPattern')} <span class="why">{errorLine}</span></p>
    {/if}
    <div class="line">
      <Icon name="replace" size={13} />
      <input
        type="text"
        bind:value={search.replacement}
        placeholder={t('search.replaceWith')}
        aria-label={t('search.replaceWith')}
        spellcheck="false"
        autocomplete="off"
        data-testid="search-replace"
        onfocus={replaceMode}
        oninput={() => (replaceMode(), changed())}
      />
    </div>
  </div>

  <div class="opts">
    <div class="scope">
      <Select class="scope-sel" testid="search-scope" label={t('search.scope')} value={search.scope} options={scopeOptions} onchange={(v) => ((search.scope = v as typeof search.scope), changed())} />
    </div>
    <label class="check"><input type="checkbox" bind:checked={search.alsoTitle} data-testid="search-field-title" onchange={changed} />{t('search.alsoTitles')}</label>
    <label class="check"><input type="checkbox" bind:checked={search.alsoSynopsis} data-testid="search-field-synopsis" onchange={changed} />{t('search.alsoSynopses')}</label>
  </div>

  <p class="sum" id="{uid}-sum" data-testid="search-summary" aria-live="polite">{search.summary}</p>
  {#if results?.skipped_ruby_boundary}
    <p class="err" role="status" data-testid="search-ruby-skipped">
      {t(results.skipped_ruby_boundary === 1 ? 'furigana.replacePreviewSkipped1' : 'furigana.replacePreviewSkipped', {
        n: formatNumber(results.skipped_ruby_boundary),
      })}
    </p>
  {/if}

  {#if showReplace || search.undo}
    <div class="acts" class:confirming={showReplace && search.confirming}>
      {#if showReplace}
        {#if search.confirming}
          <button class="quiet" onclick={() => (search.confirming = false)}>{t('search.cancel')}</button>
          <button class="act primary" data-testid="search-replace-confirm" bind:this={confirmEl} disabled={search.busy || search.searching} onclick={() => void replaceAll()}>
            {#if results?.truncated}
              {t('search.replaceConfirmTruncated', { n: formatNumber(search.total) })}
            {:else}
              {t('search.replaceConfirm', {
                matches: search.total === 1 ? t('search.match1') : t('search.matches', { n: formatNumber(search.total) }),
                scenes: search.scenes === 1 ? t('search.scene1') : t('search.scenes', { n: formatNumber(search.scenes) }),
              })}
            {/if}
          </button>
        {:else}
          <button class="act" data-testid="search-replace-all" disabled={search.busy || search.searching} onclick={() => void askAll()}>{t('search.replaceAll')}</button>
        {/if}
      {/if}
      {#if search.undo}
        <span class="done">{search.replaced === 1 ? t('search.replaced1') : t('search.replaced', { n: formatNumber(search.replaced) })}</span>
        <button class="quiet" data-testid="search-undo" disabled={search.busy} onclick={() => void search.undoReplace()}>{t('search.undo')}</button>
      {/if}
    </div>
  {/if}

  {#if results && results.docs.length}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow keys move between the hits) -->
    <ol class="results" aria-label={t('search.results')} bind:this={resultsEl} onkeydown={(e) => void onResultsKey(e)}>
      {#each results.docs as d (d.id)}
        <li class="doc" data-testid="search-doc" data-doc-id={d.id}>
          <h3 class="dt"><span class="tt">{d.title}</span><span class="n">{formatNumber(d.hits.length)}</span></h3>
          <ul>
            {#each d.hits as h (hitKey(d.id, h))}
              {@const key = hitKey(d.id, h)}
              <li class="hitrow">
                <button
                  class="hit"
                  class:on={key === current}
                  class:active={key === activeHit}
                  data-testid="search-hit"
                  data-key={key}
                  data-field={h.field}
                  data-start={h.start}
                  data-end={h.end}
                  tabindex={key === current ? 0 : -1}
                  aria-current={key === activeHit ? 'true' : undefined}
                  onclick={() => void openHit(d.id, h)}
                  onfocus={() => (stop = key)}
                >
                  <span class="where">{h.field === 'body' ? formatNumber(h.line) : t(h.field === 'title' ? 'search.fieldTitle' : 'search.fieldSynopsis')}</span>
                  <span class="ctx">{clipBefore(h.before)}{#if h.replacement !== null && showReplace}<del>{h.text}</del><ins>{h.replacement}</ins>{:else}<mark>{h.text}</mark>{/if}{clipAfter(h.after)}</span>
                </button>
                {#if showReplace}
                  <button
                    class="one"
                    data-testid="search-replace-one"
                    tabindex={key === current ? 0 : -1}
                    title={t('search.replaceOne')}
                    aria-label={t('search.replaceOneIn', { title: d.title })}
                    disabled={search.busy || search.searching}
                    onclick={() => void search.replace([{ doc: d.id, field: h.field, start: h.start, end: h.end }])}
                  >
                    <Icon name="replace" size={12} />
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
        </li>
      {/each}
    </ol>
  {/if}
</section>

<style>
  .search {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 4px 2px 8px;
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .x {
    width: 24px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .box {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 0 2px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 9px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink-3);
  }
  .line:focus-within {
    border-color: color-mix(in oklch, var(--akari) 60%, var(--line));
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
  }
  .line:has(input[aria-invalid='true']) {
    border-color: color-mix(in oklch, var(--shu) 68%, var(--line));
  }
  .line:has(input[aria-invalid='true']):focus-within {
    border-color: var(--shu);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--shu);
  }
  .line input {
    flex: 1;
    min-width: 0;
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--ink);
    outline: none;
  }
  .line input::placeholder {
    color: var(--ink-3);
  }
  .line input[aria-invalid='true'] {
    text-decoration: underline wavy color-mix(in oklch, var(--shu) 70%, transparent) 1px;
  }
  .toggles {
    flex: none;
    display: flex;
    gap: 2px;
    margin-right: -5px;
  }
  .tg {
    min-width: 24px;
    height: 22px;
    padding: 0 5px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    font-size: 12px;
    font-family: var(--sans);
    color: var(--ink-3);
    font-variant-ligatures: none;
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .glyph::before {
    content: attr(data-glyph);
  }
  .tg:hover {
    color: var(--ink-2);
    background: var(--bg-raise);
  }
  .tg[aria-pressed='true'] {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--akari) 48%, var(--line));
    background: var(--bg-raise);
  }
  .opts {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 14px;
    padding: 0 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .scope {
    flex-basis: 100%;
  }
  .scope :global(.scope-sel) {
    padding: 4px 6px;
    border-radius: var(--radius-sm);
  }
  .check {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    color: var(--ink-2);
  }
  .check:hover {
    color: var(--ink);
  }
  .check input {
    appearance: none;
    -webkit-appearance: none;
    position: relative;
    flex: none;
    margin: 0;
    width: 14px;
    height: 14px;
    border-radius: 3px;
    border: 1px solid var(--ink-3);
    background: var(--bg);
    cursor: pointer;
    transition:
      background-color 0.15s,
      border-color 0.15s;
  }
  .check:hover input:not(:checked) {
    border-color: var(--ink-2);
  }
  .check input:checked {
    background: color-mix(in oklch, var(--akari) 14%, var(--bg-raise));
    border-color: color-mix(in oklch, var(--akari) 55%, var(--line));
  }
  .check input:checked::after {
    content: '';
    position: absolute;
    left: 3px;
    top: 2px;
    width: 6.5px;
    height: 3.5px;
    border-left: 1.7px solid var(--akari);
    border-bottom: 1.7px solid var(--akari);
    transform: rotate(-45deg);
  }
  .check input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .err {
    margin: 0 2px 2px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--shu);
  }
  .err .why {
    display: block;
    color: var(--ink-3);
  }
  .sum {
    margin: 0 4px;
    min-height: 18px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
    padding: 0 2px;
  }
  .acts.confirming {
    justify-content: flex-end;
  }
  .act {
    padding: 3px 11px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    font-size: 12px;
    color: var(--ink-2);
    text-align: left;
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s;
  }
  .act:hover,
  .act:focus-visible {
    color: var(--ink);
    border-color: var(--ink-3);
    background: var(--bg-raise);
  }
  .act.primary {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
  }
  .act.primary:hover,
  .act.primary:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    border-color: var(--akari);
    color: var(--ink);
  }
  .quiet {
    padding: 3px 8px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
    transition:
      color 0.15s,
      background-color 0.15s;
  }
  .quiet:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .done {
    font-size: 12px;
    color: var(--ink-3);
  }
  .results {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .dt {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    margin: 0 6px 4px;
    font-weight: 400;
    font-family: var(--serif);
    font-size: 14px;
    color: var(--ink);
  }
  .dt .n {
    font-family: var(--sans);
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .doc ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .hitrow {
    display: flex;
    align-items: flex-start;
  }
  .hit {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 8px;
    padding: 4px 6px 4px 8px;
    border-radius: var(--radius-sm);
    text-align: left;
    font-size: 12.5px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  .hit:hover,
  .hit.active,
  .hit.on:focus-visible {
    background: var(--bg-raise);
  }
  .hit.active {
    color: var(--ink);
  }
  .hit.active::before {
    content: '';
    position: absolute;
    left: 0;
    top: 5px;
    bottom: 5px;
    width: 2px;
    border-radius: 2px;
    background: var(--akari);
  }
  .hit:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .where {
    flex: none;
    width: 54px;
    color: var(--ink-3);
    font-size: 12px;
    line-height: 18px;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ctx {
    min-width: 0;
    overflow-wrap: anywhere;
  }
  mark {
    background: color-mix(in oklch, var(--akari) 22%, transparent);
    color: var(--ink);
    padding: 0 2px;
    border-radius: 2px;
  }
  del {
    color: var(--del-ink);
    text-decoration: line-through 1px var(--del-ink);
  }
  ins {
    color: var(--ink);
    background: var(--ins-bg);
    text-decoration: underline 1px var(--ins-line);
    text-underline-offset: 2px;
    margin-left: 3px;
    padding: 0 2px;
    border-radius: 2px;
  }
  .one {
    flex: none;
    width: 24px;
    height: 24px;
    margin-top: 1px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0.72;
    transition:
      opacity 0.15s,
      color 0.15s,
      background-color 0.15s;
  }
  .hitrow:hover .one,
  .one:focus-visible {
    opacity: 1;
  }
  .one:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
</style>
