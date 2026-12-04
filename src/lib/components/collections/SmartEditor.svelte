<script lang="ts">
  import { untrack } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { ipc, KalemError, type Collection, type SmartQuery, type TextScope } from '../../ipc';
  import { board } from '../../stores/board.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { collections } from '../../stores/collections.svelte';
  import { fieldName, uniqueList } from '../../stores/fields';
  import { project } from '../../stores/project.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { findTag, tagName } from '../../stores/tags';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import { later } from '../../timers';

  const PREVIEW_MS = 200;
  const SCOPES: [TextScope, MessageKey][] = [
    ['title', 'smart.scopeTitle'],
    ['synopsis', 'smart.scopeSynopsis'],
    ['body', 'smart.scopeBody'],
  ];

  let { opener: given = null }: { opener?: HTMLElement | null } = $props();

  const uid = $props.id();
  const editing = $derived(collections.editing);
  let sheet = $state<HTMLElement | null>(null);
  let bodyEl = $state<HTMLDivElement | null>(null);
  let hasMoreBelow = $state(false);

  let base: Collection | null = null;
  let preserved: Record<string, string[]> = {};
  let name = $state('');
  let text = $state('');
  let regex = $state(false);
  let caseSensitive = $state(false);
  let scope = $state<TextScope[]>(['title', 'synopsis', 'body']);
  let statuses = $state<string[]>([]);
  let labels = $state<string[]>([]);
  let keywords = $state('');
  let keywordsStored: string[] = [];
  let rows = $state<{ id: number; key: string; value: string; stored?: string[] }[]>([]);
  let nextRow = 0;
  let nameError = $state(false);
  let saveError = $state<string | null>(null);
  let count = $state<number | null>(null);
  let previewError = $state<string | null>(null);
  let previewDetail = $state<string | null>(null);
  let counting = $state(false);
  let token = 0;

  const fields = $derived(project.info?.fields ?? []);
  const MENTIONS = 'mentions';
  const entryGroups = $derived(codex.allKeys().map((kind) => ({ kind, entries: codex.ofKind(kind) })).filter((g) => g.entries.length));
  const statusDefs = $derived(withUnknown(project.info?.statuses ?? [], statuses));
  const labelDefs = $derived(withUnknown(project.info?.labels ?? [], labels));

  const keyOptions = $derived<SelectOption[]>([...fields.map((def) => ({ value: `meta.${def.key}`, label: fieldName(def) })), { value: MENTIONS, label: t('smart.mentions') }]);

  function mentionOptions(current: string): SelectOption[] {
    const out: SelectOption[] = [];
    if (!codex.entries.length) out.push({ value: '', label: t('smart.mentionsNone') });
    if (current && !codex.find(current)) out.push({ value: current, label: current });
    for (const g of entryGroups) for (const e of g.entries) out.push({ value: e.id, label: e.title, group: codex.groupFor(g.kind) });
    return out;
  }

  function withUnknown<T extends { id: string }>(defs: readonly T[], chosen: string[]) {
    const extra = chosen.filter((id) => !defs.some((d) => d.id === id)).map((id) => ({ id, name: null, color: 'nezumi' as const }));
    return [...defs, ...extra] as (T | (typeof extra)[number])[];
  }

  function fill(c: Collection) {
    base = c;
    const q = c.query ?? { text: null, regex: false, case: false, scope: [], filters: {} };
    name = c.name;
    text = q.text ?? '';
    regex = q.regex;
    caseSensitive = q.case;
    scope = q.scope.length ? [...q.scope] : ['title', 'synopsis', 'body'];
    statuses = [...(q.filters.status ?? [])];
    labels = [...(q.filters.label ?? [])];
    keywordsStored = [...(q.filters.keywords ?? [])];
    keywords = keywordsStored.join(', ');
    rows = [
      ...Object.entries(q.filters)
        .filter(([k]) => k.startsWith('meta.'))
        .map(([k, v]) => ({ id: nextRow++, key: k, value: v.join(', '), stored: [...v] })),
      ...(q.filters[MENTIONS] ?? []).map((entryId) => ({ id: nextRow++, key: MENTIONS, value: entryId })),
    ];
    preserved = Object.fromEntries(Object.entries(q.filters).filter(([k]) => !['status', 'label', 'keywords', MENTIONS].includes(k) && !k.startsWith('meta.')));
    nameError = false;
    saveError = null;
    count = null;
    previewError = null;
    previewDetail = null;
  }

  const split = (s: string) => uniqueList(s.split(','));
  const values = (text: string, stored: string[] | undefined) => (stored && text === stored.join(', ') ? [...stored] : split(text));

  const query = $derived.by((): SmartQuery => {
    const filters: Record<string, string[]> = { ...preserved };
    if (statuses.length) filters.status = [...statuses];
    if (labels.length) filters.label = [...labels];
    const kw = values(keywords, keywordsStored);
    if (kw.length) filters.keywords = kw;
    for (const row of rows) {
      if (row.key === MENTIONS) {
        if (row.value) filters[MENTIONS] = uniqueList([...(filters[MENTIONS] ?? []), row.value]);
        continue;
      }
      const vals = values(row.value, row.stored);
      if (!row.key || !vals.length) continue;
      const key = row.key;
      filters[key] = filters[key] ? uniqueList([...filters[key], ...vals]) : vals;
    }
    const all = scope.length === 0 || scope.length === SCOPES.length;
    return {
      text: text.trim() ? text : null,
      regex,
      case: caseSensitive,
      scope: all ? [] : SCOPES.map(([s]) => s).filter((s) => scope.includes(s)),
      filters,
    };
  });

  $effect(() => {
    const c = editing;
    if (!c || !sheet) return;
    const opener = untrack(() => given ?? (document.activeElement as HTMLElement | null));
    untrack(() => {
      fill(c);
      sheet?.querySelector<HTMLInputElement>('[data-testid="collection-editor-name"]')?.focus();
    });
    return () => {
      if (opener?.isConnected) opener.focus();
    };
  });

  $effect(() => {
    if (!editing) return;
    const q = query;
    const mine = ++token;
    counting = true;
    return later('collections.preview', PREVIEW_MS, async () => {
      try {
        const ids = await ipc.collectionPreview(q);
        if (mine !== token) return;
        count = ids.length;
        previewError = null;
        previewDetail = null;
      } catch (e) {
        if (mine !== token) return;
        count = null;
        previewError = errorText(e);
        previewDetail = errorDetail(e);
      } finally {
        if (mine === token) counting = false;
      }
    });
  });

  function errorDetail(e: unknown): string {
    const raw = e instanceof Error ? e.message : String(e);
    return e instanceof KalemError ? raw.replace(/^[a-z_]+: /, '') : raw;
  }

  function errorText(e: unknown): string {
    return e instanceof KalemError && e.kind === 'invalid' ? t('smart.badRegex') : errorDetail(e);
  }

  function close() {
    token++;
    collections.closeEditor();
  }

  async function save() {
    if (!base || previewError) return;
    if (!name.trim()) {
      nameError = true;
      sheet?.querySelector<HTMLInputElement>('[data-testid="collection-editor-name"]')?.focus();
      return;
    }
    const isNew = !base.id;
    try {
      const id = await collections.saveOrThrow({ ...base, name: name.trim(), kind: 'smart', items: [], query });
      close();
      if (isNew) board.open({ kind: 'collection', id });
    } catch (e) {
      saveError = errorText(e);
    }
  }

  function toggle(list: string[], value: string, on: boolean): string[] {
    return on ? [...list.filter((v) => v !== value), value] : list.filter((v) => v !== value);
  }

  function addRow() {
    const used = new Set(rows.map((r) => r.key));
    const def = fields.find((f) => !used.has(`meta.${f.key}`)) ?? fields[0];
    const key = def ? `meta.${def.key}` : MENTIONS;
    rows = [...rows, { id: nextRow++, key, value: key === MENTIONS ? (codex.entries[0]?.id ?? '') : '' }];
    requestAnimationFrame(() => {
      const all = sheet?.querySelectorAll<HTMLElement>('[data-testid="collection-editor-field-key"]');
      all?.[all.length - 1]?.focus();
    });
  }

  function tabbables(): HTMLElement[] {
    if (!sheet) return [];
    const all = sheet.querySelectorAll<HTMLElement>('button, input, textarea, [role="combobox"], [tabindex]:not([tabindex="-1"])');
    return [...all].filter((el) => !el.matches(':disabled'));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      void save();
      return;
    }
    if (e.key !== 'Tab') return;
    const list = tabbables();
    if (!list.length) return;
    const first = list[0];
    const last = list[list.length - 1];
    const active = document.activeElement;
    if (e.shiftKey && (active === first || !sheet?.contains(active))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (active === last || !sheet?.contains(active))) {
      e.preventDefault();
      first.focus();
    }
  }

  const countText = $derived(
    previewError ? t('smart.countNone') : count === null ? t('smart.counting') : count === 1 ? t('smart.count1') : t('smart.count', { n: formatNumber(count) }),
  );
  const activeFieldCount = $derived(
    rows.filter((row) => (row.key === MENTIONS ? !!row.value : values(row.value, row.stored).length > 0)).length,
  );

  function syncScroll() {
    if (!bodyEl) {
      hasMoreBelow = false;
      return;
    }
    hasMoreBelow = bodyEl.scrollHeight - bodyEl.clientHeight - bodyEl.scrollTop > 2;
  }

  $effect(() => {
    if (!editing || !bodyEl) {
      hasMoreBelow = false;
      return;
    }
    void rows.length;
    void previewError;
    void nameError;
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
</script>

{#if editing}
  <div class="scrim" role="presentation" onclick={close}></div>
  <div
    class="sheet"
    role="dialog" data-chrome="sheet"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    tabindex="-1"
    data-testid="collection-editor"
    bind:this={sheet}
    {onkeydown}
  >
    <div class="head">
      <h2 id="{uid}-title">{t('smart.title')}</h2>
      <button class="x" title={t('smart.close')} aria-label={t('smart.close')} onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </div>

    <div class="body-wrap" class:more-below={hasMoreBelow}>
      <div class="body" bind:this={bodyEl} onscroll={syncScroll}>
        <div class="body-inner">
          <div class="field">
            <label for="{uid}-name">{t('smart.name')}</label>
            <input
              id="{uid}-name"
              data-testid="collection-editor-name"
              bind:value={name}
              aria-invalid={nameError || undefined}
              aria-describedby={nameError ? `${uid}-name-err` : undefined}
              oninput={() => (nameError = false)}
            />
            {#if nameError}
              <p class="error" id="{uid}-name-err">{t('smart.nameRequired')}</p>
            {/if}
          </div>

          <section class="group">
            <div class="field">
              <label for="{uid}-text">{t('smart.text')}</label>
              <input
                id="{uid}-text"
                data-testid="collection-editor-text"
                bind:value={text}
                placeholder={t('smart.textPlaceholder')}
                spellcheck="false"
                aria-invalid={!!previewError || undefined}
                aria-describedby={previewError ? `${uid}-text-err` : undefined}
              />
              {#if previewError}
                <p class="error" id="{uid}-text-err" data-testid="collection-editor-error" role="alert" title={previewDetail ?? undefined}>
                  {previewError}
                </p>
              {/if}
            </div>
            <div class="inline">
              <label class="choice">
                <input type="checkbox" data-testid="collection-editor-regex" bind:checked={regex} />
                {t('smart.regex')}
              </label>
              <label class="choice">
                <input type="checkbox" data-testid="collection-editor-case" bind:checked={caseSensitive} />
                {t('smart.case')}
              </label>
            </div>
            <fieldset class="chips" data-testid="collection-editor-scope">
              <legend>{t('smart.scope')}</legend>
              {#each SCOPES as [value, key] (value)}
                <label class="chip">
                  <input type="checkbox" {value} checked={scope.includes(value)} onchange={(e) => (scope = toggle(scope, value, e.currentTarget.checked) as TextScope[])} />
                  <span>{t(key)}</span>
                </label>
              {/each}
            </fieldset>
          </section>

          <section class="group">
            <fieldset class="chips" data-testid="collection-editor-status">
              <legend>{t('smart.statuses')}</legend>
              {#each statusDefs as def (def.id)}
                <label class="chip">
                  <input type="checkbox" value={def.id} checked={statuses.includes(def.id)} onchange={(e) => (statuses = toggle(statuses, def.id, e.currentTarget.checked))} />
                  <i class="sw c-{findTag(project.info?.statuses ?? [], def.id)?.color ?? 'nezumi'}" aria-hidden="true"></i>
                  <span>{tagName(def, 'status')}</span>
                </label>
              {/each}
            </fieldset>
            <fieldset class="chips" data-testid="collection-editor-label">
              <legend>{t('smart.labels')}</legend>
              {#each labelDefs as def (def.id)}
                <label class="chip">
                  <input type="checkbox" value={def.id} checked={labels.includes(def.id)} onchange={(e) => (labels = toggle(labels, def.id, e.currentTarget.checked))} />
                  <i class="sw c-{findTag(project.info?.labels ?? [], def.id)?.color ?? 'nezumi'}" aria-hidden="true"></i>
                  <span>{tagName(def, 'label')}</span>
                </label>
              {/each}
            </fieldset>
            <div class="field">
              <label for="{uid}-kw">{t('smart.keywords')}</label>
              <input id="{uid}-kw" data-testid="collection-editor-keywords" bind:value={keywords} placeholder={t('smart.keywordsPlaceholder')} aria-describedby="{uid}-kw-hint" />
              <p class="hint" id="{uid}-kw-hint">{t('smart.keywordsHint')}</p>
            </div>
          </section>

          <section class="group" aria-labelledby="{uid}-fields">
            <h3 class="legend" id="{uid}-fields">{t('smart.fields')}</h3>
            {#each rows as row, i (row.id)}
              <div class="frow" data-testid="collection-editor-field-row" role="group" aria-label={t('smart.fields')}>
                <Select
                  class="fsel"
                  testid="collection-editor-field-key"
                  label={t('smart.fieldKey')}
                  value={row.key}
                  options={keyOptions}
                  onchange={(v) => {
                    row.key = v;
                    if (row.key === MENTIONS) row.value = codex.entries[0]?.id ?? '';
                    else if (codex.find(row.value)) row.value = '';
                    row.stored = undefined;
                  }}
                />
                {#if row.key === MENTIONS}
                  <Select
                    class="fsel"
                    testid="ce-mentions"
                    label={t('smart.mentionsEntry')}
                    value={row.value}
                    options={mentionOptions(row.value)}
                    disabled={!codex.entries.length}
                    onchange={(v) => (row.value = v)}
                  />
                {:else}
                  <input data-testid="collection-editor-field-value" aria-label={t('smart.fieldValue')} placeholder={t('smart.fieldValueHint')} bind:value={row.value} />
                {/if}
                <button class="rm" title={t('smart.removeField')} aria-label={t('smart.removeField')} onclick={() => (rows = rows.filter((_, j) => j !== i))}>
                  <Icon name="close" size={12} />
                </button>
              </div>
            {/each}
            <button class="add" data-testid="collection-editor-field-add" onclick={addRow} disabled={!fields.length && !codex.entries.length}>
              <Icon name="plus" size={11} />{t('smart.addField')}
            </button>
          </section>
        </div>
      </div>
    </div>

    <div class="foot" class:more-below={hasMoreBelow}>
      {#if saveError}
        <p class="error foot-err" id="{uid}-err" data-testid="collection-editor-error" aria-live="polite">
          {saveError}
        </p>
      {/if}
      <div class="foot-bar">
        <p class="count" class:none={!!previewError || count === null} aria-live="polite" aria-busy={counting}>
          <span data-testid="collection-editor-count">{countText}</span>{#if activeFieldCount > 0}<span class="filter-sep" aria-hidden="true">·</span><span class="filter-note" data-testid="collection-editor-filter-count">{activeFieldCount === 1 ? t('smart.fieldFilter1') : t('smart.fieldFilters', { n: formatNumber(activeFieldCount) })}</span>{/if}
        </p>
        <div class="sheet-actions">
          <button class="btn-cancel" data-testid="collection-editor-cancel" onclick={close}>{t('smart.cancel')}</button>
          <button class="btn-action" data-testid="collection-editor-save" disabled={!!previewError} onclick={() => void save()}>{t('smart.save')}</button>
        </div>
      </div>
    </div>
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
    width: min(408px, 100vw);
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.32s var(--ease);
    display: flex;
    flex-direction: column;
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 22px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .body-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .body-wrap.more-below::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 28px;
    pointer-events: none;
    background: linear-gradient(to bottom, transparent, color-mix(in oklch, var(--bg-drawer) 84%, transparent) 58%, var(--bg-drawer));
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 12px 22px 12px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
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
    width: 28px;
    height: 28px;
    border-radius: 6px;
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
    border-top: 1px solid var(--line-soft);
    padding: 11px 0 2px;
  }
  fieldset {
    border: 0;
    margin: 0 0 10px;
    padding: 0;
    min-width: 0;
  }
  legend,
  .legend,
  .field label {
    display: block;
    padding: 0;
    margin: 0 0 5px;
    font-size: 13px;
    font-weight: 400;
    color: var(--ink-2);
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 10px;
  }
  input:not([type='checkbox']),
  .frow :global(.fsel) {
    width: 100%;
    min-width: 0;
    min-height: 32px;
    padding: 5px 9px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font: inherit;
    font-size: 13.5px;
    line-height: 1.35;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  input[aria-invalid='true'] {
    border-color: var(--shu);
  }
  input:focus-visible,
  .frow :global(.fsel:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 0;
    border-color: var(--line);
  }
  input[aria-invalid='true']:focus-visible {
    border-color: var(--shu);
    outline-color: var(--shu);
  }
  .inline {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 18px;
    margin: -3px 0 8px;
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 0;
    font-size: 13.5px;
    color: var(--ink);
    cursor: pointer;
  }
  .choice input {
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
  .choice:hover input:not(:checked) {
    border-color: var(--ink-2);
  }
  .choice input:checked {
    background: var(--akari);
    border-color: var(--akari);
  }
  .choice input:checked::after {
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
  .choice input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .chips legend {
    width: 100%;
  }
  .chip {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 3px 11px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 13px;
    color: var(--ink-2);
    cursor: pointer;
    transition:
      color 0.15s,
      border-color 0.15s,
      background-color 0.15s,
      box-shadow 0.15s;
  }
  .chip:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .chip input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .chip:has(input:checked) {
    color: var(--ink);
    border-color: var(--akari);
    background: color-mix(in oklch, var(--akari) 16%, transparent);
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 45%, transparent);
  }
  .chip:has(input:checked)::before {
    content: '';
    flex: none;
    width: 7px;
    height: 4px;
    margin: 0 -1px 2px 0;
    border-left: 1.7px solid var(--akari);
    border-bottom: 1.7px solid var(--akari);
    transform: rotate(-45deg);
  }
  .chip:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .sw {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--c);
  }
  .frow {
    display: grid;
    grid-template-columns: minmax(118px, 0.9fr) minmax(0, 1.3fr) 28px;
    gap: 6px;
    align-items: center;
    margin-bottom: 8px;
  }
  .rm {
    width: 28px;
    height: 28px;
    display: grid;
    place-items: center;
    border-radius: 5px;
    color: var(--ink-3);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .rm:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .rm:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-bottom: 4px;
    padding: 4px 8px 4px 6px;
    border-radius: 5px;
    font-size: 13px;
    color: var(--ink-2);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .add:hover:not(:disabled) {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .add:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .add:disabled {
    color: var(--ink-3);
    cursor: not-allowed;
  }
  .hint {
    margin: 5px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    line-height: 1.45;
    color: var(--shu);
    overflow-wrap: anywhere;
  }
  .foot {
    position: relative;
    z-index: 1;
    flex: none;
    border-top: 1px solid var(--line-soft);
    padding: 12px 22px 16px;
    background: var(--bg-drawer);
    transition:
      border-color 0.15s,
      box-shadow 0.15s;
  }
  .foot.more-below {
    border-top-color: var(--line);
    box-shadow: 0 -8px 18px -8px color-mix(in oklch, var(--shadow) 65%, transparent);
  }
  .foot-err {
    margin: 0 0 10px;
  }
  .foot-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .count {
    margin: 0;
    font-size: 14px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .count.none {
    color: var(--ink-3);
  }
  .filter-sep {
    margin: 0 6px;
    color: var(--ink-3);
  }
  .filter-note {
    font-size: 13px;
    color: var(--ink-2);
  }
  .sheet-actions {
    margin-left: auto;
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
    .x,
    .choice input,
    .chip,
    .rm,
    .add,
    .foot {
      transition: none;
    }
  }
</style>
