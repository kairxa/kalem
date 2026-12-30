<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { autosize } from '../../actions/autosize';
  import { unfold, UNFOLD_MS } from '../../actions/motion';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import type { BinderNode } from '../../ipc';
  import { isMobileOs } from '../../platform';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { displayValue, fieldName, oneLine, sameValue } from '../../stores/fields';
  import { project } from '../../stores/project.svelte';
  import { docsIn } from '../../stores/board';
  import { settings } from '../../stores/settings.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import FieldControl, { type FieldCommit } from './FieldControl.svelte';
  import KeywordsInput, { keywordsPatch } from './KeywordsInput.svelte';
  import AuthorNotesSection from './AuthorNotesSection.svelte';

  let { node, summary = '' }: { node: BinderNode; summary?: string } = $props();

  const uid = $props.id();
  // svelte-ignore state_referenced_locally (one doc per instance)
  const id = node.id;
  const fields = $derived(project.info?.fields ?? []);
  const plotlines = $derived(project.info?.plotlines ?? []);
  const extra = $derived(
    Object.keys(node.meta)
      .filter((k) => !fields.some((f) => f.key === k))
      .sort(),
  );
  const povs = $derived.by(() => {
    const tree = binder.tree;
    if (!tree) return [];
    const seen = new Set<string>();
    for (const doc of docsIn(tree.manuscript)) {
      const v = codex.refText(displayValue(doc.meta.pov)).trim();
      if (v) seen.add(v);
    }
    return [...seen].sort((a, b) => a.localeCompare(b));
  });

  let synopsis = $state('');
  let synDirty = false;
  $effect(() => {
    const now = oneLine(node.synopsis);
    if (untrack(() => synDirty)) return;
    synopsis = now;
  });

  async function saveSynopsis() {
    if (!synDirty) return;
    synDirty = false;
    const clean = oneLine(synopsis);
    if (clean === oneLine(node.synopsis)) return;
    if (!(await binder.setMeta(id, { synopsis: clean || null }))) synDirty = true;
  }

  onDestroy(() => void saveSynopsis());

  function onSynKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void saveSynopsis();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      synDirty = false;
      synopsis = oneLine(node.synopsis);
    }
  }

  const open = $derived(settings.detailsOpen);

  const blank = (v: unknown) => v === null || v === undefined || (typeof v === 'string' && v.trim() === '') || (Array.isArray(v) && v.length === 0);
  let added = $state<string[]>([]);
  let adding = $state(false);
  let advancedOpen = $state(false);
  let advEl = $state<HTMLDivElement>();
  let advTimer: ReturnType<typeof setTimeout> | null = null;

  function revealAdvanced() {
    if (!advEl?.isConnected) return;
    const scroller = advEl.closest<HTMLElement>('.scroller');
    const meter = document.querySelector<HTMLElement>('[data-testid="write-view"] [data-testid="target-meter"]');
    if (!scroller || !meter) {
      advEl.scrollIntoView?.({ block: 'nearest' });
      return;
    }
    const need = advEl.getBoundingClientRect().bottom - (meter.getBoundingClientRect().top - 20);
    if (need > 0) scroller.scrollTop += Math.ceil(need);
  }

  const nextFrame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));

  async function toggleAdvanced() {
    advancedOpen = !advancedOpen;
    if (advTimer !== null) {
      clearTimeout(advTimer);
      advTimer = null;
    }
    if (!advancedOpen) return;
    await tick();
    await nextFrame();
    await nextFrame();
    if (!advancedOpen || !advEl?.isConnected) return;
    revealAdvanced();
    advTimer = setTimeout(() => {
      advTimer = null;
      revealAdvanced();
    }, UNFOLD_MS + 30);
  }

  $effect(() => () => {
    if (advTimer !== null) {
      clearTimeout(advTimer);
      advTimer = null;
    }
  });
  $effect(() => {
    const now = fields.filter((f) => !blank(node.meta[f.key])).map((f) => f.key);
    const more = now.filter((k) => !untrack(() => added).includes(k));
    if (more.length) added = [...untrack(() => added), ...more];
  });
  const shownFields = $derived(fields.filter((f) => !blank(node.meta[f.key]) || added.includes(f.key)));
  const primaryShownFields = $derived(shownFields.filter((f) => f.key !== 'story_sort'));
  const storySortField = $derived(shownFields.find((f) => f.key === 'story_sort') ?? null);
  const hiddenFields = $derived(fields.filter((f) => !shownFields.includes(f)));

  async function addField(key: string) {
    added = [...added, key];
    adding = false;
    await focusField(key);
  }

  const kept = new Map<string, string>();
  const keep = (key: string) => (draft: string | null) => (draft === null ? kept.delete(key) : kept.set(key, draft));

  export async function focusField(key: string): Promise<boolean> {
    if (!settings.detailsOpen) settings.set('detailsOpen', true);
    if (key === 'story_sort' || key === 'doc_type') advancedOpen = true;
    if (key !== 'keywords' && fields.some((f) => f.key === key) && !added.includes(key)) added = [...added, key];
    await tick();
    const el = document.getElementById(key === 'keywords' ? `${uid}-kwi` : key === 'doc_type' ? `${uid}-doctype-ctl` : `${uid}-f-${key}`);
    if (!el) return false;
    el.focus({ preventScroll: true });
    setTimeout(() => el.isConnected && el.scrollIntoView?.({ block: 'nearest' }), UNFOLD_MS + 20);
    return true;
  }

  function setField(key: string, value: FieldCommit): Promise<boolean> {
    return binder.setMeta(id, (n) => {
      const next = typeof value === 'function' ? value(n.meta[key]) : value;
      return sameValue(next, n.meta[key] ?? null) ? null : { meta: { [key]: next } };
    });
  }
</script>

<div class="inspector" data-testid="inspector">
  <section class="part syn">
    <label class="nh" data-leader-target for="{uid}-syn">{t('meta.synopsis')}</label>
    <textarea
      id="{uid}-syn"
      rows={isMobileOs() ? 1 : 2}
      bind:value={synopsis}
      use:autosize={synopsis}
      placeholder={t('inspector.addSynopsis')}
      data-testid="inspector-synopsis"
      oninput={() => {
        synDirty = true;
        if (/[\r\n]/.test(synopsis)) synopsis = synopsis.replace(/[\r\n]+/g, ' ');
      }}
      onblur={() => void saveSynopsis()}
      onkeydown={onSynKey}
    ></textarea>
  </section>

  <button
    class="dtog"
    class:open
    data-testid="margin-details-toggle"
    aria-expanded={open}
    aria-controls="{uid}-details"
    title={open ? t('margin.detailsHide') : t('margin.detailsShow')}
    onclick={() => settings.set('detailsOpen', !open)}
  >
    <Icon name="chev" size={9} class="chev" />
    <span>{t('margin.details')}</span>
    {#if summary && !open}
      <span class="msum">{summary}</span>
    {/if}
  </button>

  {#if open}
    <div class="details" id="{uid}-details" role="region" aria-label={t('margin.details')} data-testid="margin-details" transition:unfold>
      <div class="details-in">
        <section class="part">
          <div class="nh" id="{uid}-kw">{t('meta.keywords')}</div>
          <KeywordsInput
            value={node.keywords}
            inputId="{uid}-kwi"
            labelledby="{uid}-kw"
            kept={kept.get(' keywords')}
            onkeep={keep(' keywords')}
            oncommit={(update) => binder.setMeta(id, (n) => keywordsPatch(n.keywords, update))}
          />
        </section>

        <section class="part fields">
          {#each primaryShownFields as def (def.key)}
            {@const inputId = `${uid}-f-${def.key}`}
            <div class="field" data-testid="inspector-field" data-key={def.key} data-type={def.type}>
              {#if def.type === 'plotlines'}
                <span class="nh" id="{inputId}-l">{fieldName(def)}</span>
              {:else}
                <label class="nh" for={inputId} id="{inputId}-l">{fieldName(def)}</label>
              {/if}
              <FieldControl
                {def}
                value={node.meta[def.key]}
                {plotlines}
                suggestions={def.key === 'pov' ? povs : []}
                {inputId}
                labelledby="{inputId}-l"
                kept={kept.get(def.key)}
                onkeep={keep(def.key)}
                oncommit={(v) => setField(def.key, v)}
              />
            </div>
          {/each}
          {#each extra as key (key)}
            <div class="field ro" data-testid="inspector-extra" data-key={key}>
              <span class="nh">{key}</span>
              <span class="val">{displayValue(node.meta[key]) || t('inspector.empty')}</span>
            </div>
          {/each}
          {#if hiddenFields.length}
            <div class="add">
              <button class="add-tog" data-testid="inspector-add-field" aria-expanded={adding} aria-controls="{uid}-add" onclick={() => (adding = !adding)}>
                {t('inspector.addField')}
              </button>
              {#if adding}
                <div class="add-list" id="{uid}-add" role="group" aria-label={t('inspector.addField')}>
                  {#each hiddenFields as def (def.key)}
                    <button class="add-one" data-testid="inspector-add-field-choice" data-key={def.key} onclick={() => void addField(def.key)}>{fieldName(def)}</button>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
        </section>

        <AuthorNotesSection {node} />

        <section class="part adv">
          <button
            type="button"
            class="adv-tog"
            class:open={advancedOpen}
            data-testid="inspector-advanced-toggle"
            aria-expanded={advancedOpen}
            aria-controls="{uid}-adv"
            onclick={toggleAdvanced}
          >
            <Icon name="chev" size={8} class="chev" />
            <span>{t('inspector.advanced')}</span>
          </button>
          {#if advancedOpen}
            <div class="adv-body" id="{uid}-adv" data-testid="inspector-advanced" bind:this={advEl}>
              {#if storySortField}
                {@const def = storySortField}
                {@const inputId = `${uid}-f-${def.key}`}
                <div class="field" data-testid="inspector-field" data-key={def.key} data-type={def.type}>
                  <label class="nh" for={inputId} id="{inputId}-l">{fieldName(def)}</label>
                  <FieldControl
                    {def}
                    value={node.meta[def.key]}
                    {plotlines}
                    {inputId}
                    labelledby="{inputId}-l"
                    kept={kept.get(def.key)}
                    onkeep={keep(def.key)}
                    oncommit={(v) => setField(def.key, v)}
                  />
                </div>
              {/if}
              <div class="field">
                <div class="nh" id="{uid}-doctype">{t('inspector.docType')}</div>
                {#if node.doc_type && node.doc_type !== 'comic' && node.doc_type !== 'prose'}
                  <div class="ro" data-testid="inspector-doc-type-readonly">
                    <span class="val">{node.doc_type}</span>
                  </div>
                {:else}
                  <Select
                    id="{uid}-doctype-ctl"
                    labelledby="{uid}-doctype"
                    testid="inspector-doc-type"
                    value={node.doc_type === 'comic' ? 'comic' : 'prose'}
                    options={[
                      { value: 'prose', label: t('inspector.docTypeProse') },
                      { value: 'comic', label: t('inspector.docTypeComic') },
                    ]}
                    onchange={(next) => {
                      void binder.setMeta(id, { doc_type: next === 'comic' ? 'comic' : null });
                    }}
                  />
                {/if}
              </div>
            </div>
          {/if}
        </section>
      </div>
    </div>
  {/if}
</div>

<style>
  .inspector {
    display: flex;
    flex-direction: column;
    padding-bottom: 4px;
  }
  .dtog {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    margin: 14px -6px 0;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
    transition: color 0.2s;
  }
  .dtog:hover,
  .dtog.open {
    color: var(--ink-2);
  }
  .dtog:focus-visible,
  .adv-tog:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .adv {
    border-top: 1px solid var(--line-soft);
    padding-top: 10px;
  }
  .adv-tog {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 0 -6px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
    transition: color 0.18s;
  }
  .adv-tog:hover,
  .adv-tog.open {
    color: var(--ink-2);
  }
  .adv-tog :global(.chev) {
    transition: transform 0.2s var(--ease);
  }
  .adv-tog.open :global(.chev) {
    transform: rotate(90deg);
  }
  .adv-body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-top: 10px;
  }
  .dtog :global(.chev) {
    transition: transform 0.2s var(--ease);
  }
  .dtog.open :global(.chev) {
    transform: rotate(90deg);
  }
  .details-in {
    display: flex;
    flex-direction: column;
    gap: 22px;
    padding-top: 12px;
  }
  .part {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 14px;
    line-height: 1.48;
    color: var(--ink-2);
  }
  .nh {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .syn textarea {
    resize: none;
    overflow: hidden;
    margin: 0 -6px;
    padding: 2px 6px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    line-height: 1.5;
    color: var(--ink-2);
    outline: none;
    font-variation-settings: 'opsz' 14;
    transition:
      border-color 0.2s,
      color 0.2s;
  }
  .syn textarea::placeholder {
    color: var(--ink-3);
  }
  .syn textarea:hover {
    border-color: var(--line-soft);
  }
  :global(.note.hot) .syn textarea {
    color: var(--ink);
  }
  .syn textarea:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    background: var(--bg);
    color: var(--ink);
  }
  .msum {
    margin-left: 6px;
    font-size: 12px;
    letter-spacing: 0;
    text-transform: none;
    color: var(--ink-3);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    min-width: 0;
  }
  .fields {
    gap: 10px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
    scroll-margin-bottom: 84px;
  }
  .adv-body {
    scroll-margin-bottom: 84px;
  }
  .ro .val {
    color: var(--ink-3);
    overflow-wrap: anywhere;
  }
  .add {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .add-tog,
  .add-one {
    margin: 0 -6px;
    padding: 1px 6px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--ink-3);
    text-align: left;
  }
  .add-list {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 10px;
    padding-left: 6px;
  }
  .add-one {
    color: var(--ink-2);
  }
  .add-tog:hover,
  .add-one:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .add-tog:focus-visible,
  .add-one:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  @media (prefers-reduced-motion: reduce) {
    .syn textarea,
    .dtog,
    .dtog :global(.chev) {
      transition: none;
    }
  }
</style>
