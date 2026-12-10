<script lang="ts">
  import { onDestroy, tick, untrack } from 'svelte';
  import { autosize } from '../../actions/autosize';
  import { isImeKey } from '../../editor/ime';
  import { t, type MessageKey } from '../../i18n';
  import type { Alias, AliasCase, CodexEntry, CodexKind, Ink } from '../../ipc';
  import { board } from '../../stores/board.svelte';
  import { codex, inkOf } from '../../stores/codex.svelte';
  import { customId, entryKey } from '../../codex/kinds';
  import { collections, EMPTY_QUERY } from '../../stores/collections.svelte';
  import { oneLine, sameValue } from '../../stores/fields';
  import { names } from '../../stores/names.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { entryRelationsAll, personFromEntry, relationText } from '../../names/family';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';
  import { INKS } from '../collections/collectionMenu';
  import Icon from '../ui/Icon.svelte';
  import EntryPortrait from './EntryPortrait.svelte';
  import { entryFieldText, entryFieldValue, fieldLabel } from './fields';
  import { openEntry, openMention } from './open';

  let { entry }: { entry: CodexEntry } = $props();

  const uid = $props.id();
  // svelte-ignore state_referenced_locally (one entry per instance)
  const id = entry.id;
  const kindPatch = (key: string) => {
    const c = customId(key);
    return c === null ? { kind: key as Exclude<CodexKind, 'custom'> } : { kind: 'custom' as const, custom_kind: c };
  };
  const CASES: [AliasCase, MessageKey][] = [
    ['auto', 'codex.case.auto'],
    ['sensitive', 'codex.case.sensitive'],
    ['insensitive', 'codex.case.insensitive'],
  ];

  let summary = $state('');
  let sumDirty = false;
  $effect(() => {
    const now = oneLine(entry.summary);
    if (untrack(() => sumDirty)) return;
    summary = now;
  });

  async function saveSummary() {
    if (!sumDirty) return;
    sumDirty = false;
    const clean = oneLine(summary);
    if (clean === oneLine(entry.summary)) return;
    if (!(await codex.set(id, { summary: clean || null }))) sumDirty = true;
  }
  onDestroy(() => void saveSummary());

  function onSummaryKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Enter') {
      e.preventDefault();
      void saveSummary();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      sumDirty = false;
      summary = oneLine(entry.summary);
    }
  }

  let aliasText = $state('');
  let aliasMenu = $state<number | null>(null);
  let aliasInput = $state<HTMLInputElement>();
  // svelte-ignore state_referenced_locally (synced by the effect below)
  let aliases = $state.raw<Alias[]>(entry.aliases);
  let aliasWrites = 0;
  let aliasQueue: Promise<unknown> = Promise.resolve();
  let armed = $state(false);
  $effect(() => {
    const now = entry.aliases;
    if (untrack(() => aliasWrites) === 0) aliases = now;
  });

  function setAliases(next: Alias[]): Promise<boolean> {
    aliases = next;
    armed = false;
    aliasWrites++;
    const run = aliasQueue
      .then(() => codex.set(id, { aliases: next }))
      .then((ok) => {
        if (--aliasWrites === 0) aliases = entry.aliases;
        return ok;
      });
    aliasQueue = run;
    return run;
  }

  async function addAliases(raw: string) {
    const have = new Set(aliases.map((a) => a.text));
    const add = raw
      .split(',')
      .map((s) => s.replace(/\s+/g, ' ').trim())
      .filter((s) => s && !have.has(s) && s !== entry.title && have.add(s));
    aliasText = '';
    if (add.length) await setAliases([...aliases, ...add.map((text) => ({ text, case: 'auto' as const, disabled: false }))]);
  }

  function onAliasKey(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key !== 'Backspace') armed = false;
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      void addAliases(aliasText);
    } else if (e.key === 'Backspace' && !aliasText && aliases.length) {
      e.preventDefault();
      if (e.repeat) return;
      if (!armed) armed = true;
      else void setAliases(aliases.slice(0, -1));
    } else if (e.key === 'Escape' && armed) {
      e.preventDefault();
      e.stopPropagation();
      armed = false;
    } else if (e.key === 'Escape' && aliasText) {
      e.preventDefault();
      e.stopPropagation();
      aliasText = '';
    }
  }

  function aliasItems(i: number): MenuItem[] {
    const a = aliases[i];
    const patch = (change: Partial<Alias>) => void setAliases(aliases.map((x, j) => (j === i ? { ...x, ...change } : x)));
    return [
      {
        kind: 'group',
        id: 'case',
        label: t('codex.aliasCase'),
        value: t(CASES.find(([c]) => c === a.case)![1]),
        choices: CASES.map(([c, key]) => ({ id: c, label: t(key), checked: a.case === c, run: () => a.case !== c && patch({ case: c }) })),
      },
      { id: 'disabled', label: t(a.disabled ? 'codex.aliasEnable' : 'codex.aliasDisable'), run: () => patch({ disabled: !a.disabled }) },
      { id: 'remove', label: t('codex.aliasRemove', { text: a.text }), danger: true, run: () => void setAliases(aliases.filter((_, j) => j !== i)) },
    ];
  }

  const fieldKeys = $derived(Object.keys(entry.meta));
  const fieldWide = $derived.by(() => {
    const out = fieldKeys.map((k) => {
      const s = entryFieldText(entry.meta[k]);
      return !s.editable || s.text.length > 12;
    });
    let col = 0;
    for (let i = 0; i < out.length; i++) {
      if (out[i]) {
        col = 0;
      } else if (col === 0 && (i + 1 >= out.length || out[i + 1])) {
        out[i] = true;
      } else {
        col = 1 - col;
      }
    }
    return out;
  });
  const typed = new Set<string>();
  async function commitField(key: string, input: HTMLInputElement) {
    if (!typed.has(key)) return;
    typed.delete(key);
    const value = entryFieldValue(entry.meta[key], input.value);
    if (sameValue(value, entry.meta[key])) return;
    if (!(await codex.setField(id, key, value))) typed.add(key);
  }

  function onFieldKey(e: KeyboardEvent, key: string) {
    if (isImeKey(e)) return;
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') {
      e.preventDefault();
      void commitField(key, input);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      typed.delete(key);
      input.value = entryFieldText(entry.meta[key]).text;
    }
  }

  const linked = $derived(entry.link !== false);
  let linkOffSeen = $state(false);
  $effect(() => {
    if (!linked) linkOffSeen = true;
  });
  const showLink = $derived(entry.kind === 'lore' || !linked || linkOffSeen);
  async function setLink(on: boolean) {
    if (on === linked) return;
    if ((await codex.set(id, { link: on })) && on) codex.onMentionsUpdated([id]);
  }
  const relations = $derived(entryRelationsAll(entry, codex.entries));
  function openFamily(opener: HTMLElement) {
    ui.familyPanel = { person: personFromEntry(entry, null, names.info?.cultures ?? []), entry: id, opener };
  }

  const appears = $derived(codex.mentions[id]);
  $effect(() => {
    if (linked) void codex.ensureMentions(id);
  });

  async function saveCollection() {
    const name = t('codex.mentionsOf', { title: entry.title });
    const made = await collections.save({
      id: '',
      name,
      kind: 'smart',
      color: 'fuji',
      items: [],
      query: { ...structuredClone(EMPTY_QUERY), filters: { mentions: [id] } },
    });
    if (made) board.open({ kind: 'collection', id: made });
  }

  const count = (n: number) => (n === 1 ? t('codex.mentionCount1') : t('codex.mentionCount', { n: formatNumber(n) }));

  async function focusAliasInput() {
    await tick();
    aliasInput?.focus();
  }
</script>

<div class="fields" data-testid="entry-fields">
  <EntryPortrait {entry} />

  <section class="note">
    <label class="nh" for="{uid}-sum">{t('codex.summary')}</label>
    <textarea
      id="{uid}-sum"
      class="summary"
      rows="2"
      bind:value={summary}
      use:autosize={summary}
      placeholder={t('codex.summaryPlaceholder')}
      data-testid="entry-summary"
      oninput={() => {
        sumDirty = true;
        if (/[\r\n]/.test(summary)) summary = summary.replace(/[\r\n]+/g, ' ');
      }}
      onblur={() => void saveSummary()}
      onkeydown={onSummaryKey}
    ></textarea>
  </section>

  <section class="note">
    <span class="nh" id="{uid}-al">{t('codex.aliases')}</span>
    <div class="chips" role="group" aria-labelledby="{uid}-al">
      {#each aliases as alias, i (alias.text)}
        <span
          class="chip"
          class:off={alias.disabled}
          class:armed={armed && i === aliases.length - 1}
          data-testid="entry-alias"
          data-text={alias.text}
          data-case={alias.case}
          data-disabled={alias.disabled ? 'true' : 'false'}
        >
          <button
            class="ct alias-ct"
            aria-haspopup="menu"
            aria-expanded={aliasMenu === i}
            aria-label={t('codex.aliasMenu', { text: alias.text })}
            title={alias.disabled ? t('codex.aliasDisabled') : t(CASES.find(([c]) => c === alias.case)![1])}
            onclick={() => (aliasMenu = aliasMenu === i ? null : i)}
            ><span class="alias-txt">{alias.text}</span>{#if alias.case !== 'auto'}<i class="case" aria-hidden="true" data-mark={alias.case === 'sensitive' ? 'Aa' : 'aA'}></i>{/if}</button
          >
          <button class="x alias-x" aria-label={t('codex.aliasRemove', { text: alias.text })} onclick={() => void setAliases(aliases.filter((_, j) => j !== i)).then(focusAliasInput)}>
            <Icon name="close" size={9} />
          </button>
          {#if aliasMenu === i}
            <RowMenu
              label={t('codex.aliasMenu', { text: alias.text })}
              testid="entry-alias-menu"
              align="left"
              open="case"
              items={aliasItems(i)}
              onclose={() => (aliasMenu = null)}
            />
          {/if}
        </span>
      {/each}
      <input
        class="alias-in"
        bind:this={aliasInput}
        bind:value={aliasText}
        data-testid="entry-alias-input"
        aria-label={t('codex.aliasInput')}
        placeholder={t('codex.aliasInput')}
        title={t('codex.aliasHint')}
        aria-describedby={armed ? `${uid}-armed` : undefined}
        onkeydown={onAliasKey}
        oninput={() => (armed = false)}
        onblur={() => {
          armed = false;
          if (aliasText.trim()) void addAliases(aliasText);
        }}
      />
      {#if armed && aliases.length}
        <span class="visually-hidden" id="{uid}-armed" role="status">{t('codex.aliasBackspace', { text: aliases[aliases.length - 1].text })}</span>
      {/if}
    </div>
  </section>

  {#if showLink}
    <section class="note link">
      <span class="nh" id="{uid}-lk">{t('codex.link')}</span>
      <button class="switch" role="switch" aria-checked={linked} aria-labelledby="{uid}-lk" title={t('codex.linkHint')} data-testid="entry-link" onclick={() => void setLink(!linked)}>
        <i aria-hidden="true"></i>
      </button>
    </section>
  {/if}

  {#if entry.kind === 'character' || relations.length}
    <section class="note" aria-labelledby="{uid}-fam">
      <span class="nh" id="{uid}-fam">{t('family.title')}</span>
      {#if relations.length}
        <ul class="rels" data-testid="entry-relations">
          {#each relations as r (r.relation + r.other.id)}
            <li>
              <button class="rel" data-testid="entry-relation" data-relation={r.relation} data-of={r.other.id} onclick={() => void openEntry(r.other.id)}>{relationText(r.relation, r.other.title)}</button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if entry.kind === 'character'}
        <button class="act fam" data-testid="entry-family" aria-label={t('family.openFor', { name: entry.title })} onclick={(e) => openFamily(e.currentTarget)}>
          <Icon name="family" size={12} />{t('family.button')}
        </button>
      {/if}
    </section>
  {/if}

  {#if fieldKeys.length}
    <section class="note" aria-labelledby="{uid}-f">
      <span class="nh" id="{uid}-f">{t('codex.fields')}</span>
      <div class="colophon-box c-{inkOf(entry)}">
        {#each fieldKeys as key, idx (key)}
          {@const shown = entryFieldText(entry.meta[key])}
          <div class="field" class:wide={fieldWide[idx]} data-testid="entry-field" data-key={key}>
            <label for="{uid}-f-{key}">{fieldLabel(key)}</label>
            {#if shown.editable}
              <input
                id="{uid}-f-{key}"
                data-testid="entry-field-input"
                placeholder="—"
                value={shown.text}
                oninput={() => typed.add(key)}
                onblur={(e) => void commitField(key, e.currentTarget)}
                onkeydown={(e) => onFieldKey(e, key)}
              />
            {:else}
              <textarea
                id="{uid}-f-{key}"
                class="ro"
                data-testid="entry-field-input"
                rows="1"
                readonly
                title={t('codex.fieldInFile')}
                value={shown.text}
                use:autosize={shown.text}
              ></textarea>
            {/if}
          </div>
        {/each}
      </div>
    </section>
  {/if}

  <section class="note" data-testid="appears-in" aria-labelledby="{uid}-ap">
    <span class="nh" id="{uid}-ap">{t('codex.appearsIn')}</span>
    {#if !linked}
      <p class="quiet" data-testid="appears-off">{t('codex.linkOff')}</p>
    {:else if !appears}
      <p class="quiet">{t('codex.appearsLoading')}</p>
    {:else if !appears.length}
      <p class="quiet">{t('codex.appearsNone')}</p>
    {:else}
      {@const maxMentions = Math.max(...appears.map((m) => m.count), 1)}
      <ul class="appears">
        {#each appears as m (m.doc)}
          <li>
            <button class="ap" data-testid="appears-row" data-doc-id={m.doc} data-count={m.count} title={m.path} onclick={() => void openMention(m.doc, m.first_start, m.first_end)}>
              <span class="t">{m.title}</span>
              <span class="m-meta c-{inkOf(entry)}">
                <span class="m-track" aria-hidden="true">
                  <i class="m-bar" style:width="{Math.max(25, Math.round((m.count / maxMentions) * 100))}%"></i>
                </span>
                <span class="n" aria-label={count(m.count)}>{formatNumber(m.count)}×</span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  <fieldset class="note" data-testid="entry-kind">
    <legend class="nh">{t('codex.kind')}</legend>
    <div class="radios">
      {#each codex.allKeys() as kind (kind)}
        <label class="pill c-{codex.inkFor(kind)}">
          <input type="radio" name="{uid}-kind" value={kind} data-kind={kind} checked={entryKey(entry) === kind} onchange={() => void codex.set(id, kindPatch(kind))} />
          <i class="dot" aria-hidden="true"></i>
          <span>{codex.labelFor(kind)}</span>
        </label>
      {/each}
    </div>
  </fieldset>

  <fieldset class="note" data-testid="entry-tint">
    <legend class="nh">{t('codex.tint')}</legend>
    <div class="swatches">
      <label class="sw c-{codex.inkFor(entryKey(entry))}" title={t('codex.tintKind')}>
        <input type="radio" name="{uid}-tint" value="kind" data-ink="kind" aria-label={t('codex.tintKind')} checked={!entry.tint} onchange={() => void codex.set(id, { tint: null })} />
        <i class="kind" aria-hidden="true"></i>
      </label>
      {#each INKS as ink (ink)}
        <label class="sw c-{ink}" title={t(`ink.${ink}` as MessageKey)}>
          <input
            type="radio"
            name="{uid}-tint"
            value={ink}
            data-ink={ink}
            aria-label={t(`ink.${ink}` as MessageKey)}
            checked={entry.tint === ink}
            onchange={() => void codex.set(id, { tint: ink as Ink })}
          />
          <i aria-hidden="true"></i>
        </label>
      {/each}
    </div>
  </fieldset>

  <details class="ondisk" data-testid="entry-on-disk">
    <summary>{t('codex.onDisk')}</summary>
    <p class="disk-hint">{t('codex.onDiskHint')}</p>
    <code class="disk-path">{#each entry.path.split('/') as seg, i}{#if i > 0}/<wbr />{/if}<span class="disk-seg">{seg}</span>{/each}</code>
  </details>

  <div class="actions">
    <span class="lead" aria-hidden="true">{t('codex.saveAs')}</span>
    <button class="act" data-testid="appears-collection" aria-label={t('codex.appearsCollection')} onclick={() => void saveCollection()}>
      <Icon name="collection" size={12} />{t('codex.saveAsCollection')}
    </button>
    <button class="act" data-testid="entry-template-save" aria-label={t('codex.saveTemplate')} onclick={() => void codex.saveTemplate(id, entry.title)}>
      <Icon name="copy" size={12} />{t('codex.saveAsTemplate')}
    </button>
  </div>
</div>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .note {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 14px;
    line-height: 1.48;
    color: var(--ink-2);
    border: 0;
    margin: 0;
    padding: 0;
    min-width: 0;
  }
  .nh {
    padding: 0;
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  fieldset .nh {
    margin-bottom: 4px;
  }
  .summary {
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
    transition: border-color 0.2s;
  }
  .summary::placeholder {
    color: var(--ink-3);
  }
  .summary:hover {
    border-color: var(--line-soft);
  }
  .summary:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg);
    color: var(--ink);
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
  }
  .chip {
    position: relative;
    display: inline-flex;
    align-items: center;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 13px;
    color: var(--ink);
  }
  .chip.armed {
    border-color: color-mix(in oklch, var(--shu) 70%, transparent);
    background: color-mix(in oklch, var(--shu) 12%, transparent);
  }
  .chip.off .ct {
    color: var(--ink-3);
  }
  .chip.off .alias-txt {
    text-decoration: line-through;
    text-decoration-color: var(--ink-3);
  }
  .ct {
    display: inline-flex;
    align-items: baseline;
    gap: 5px;
    padding: 1px 2px 1px 9px;
    border-radius: var(--radius-pill) 0 0 var(--radius-pill);
  }
  .case {
    font-style: normal;
    font-size: 11px;
    color: var(--ink-3);
  }
  .case::before {
    content: attr(data-mark);
  }
  .x {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin-right: 1px;
    border-radius: 50%;
    color: var(--ink-3);
  }
  .ct:hover,
  .x:hover {
    color: var(--ink);
  }
  .ct:focus-visible,
  .x:focus-visible,
  .act:focus-visible,
  .ap:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .chip :global(.menu) {
    top: calc(100% + 4px);
  }
  .alias-in {
    flex: 1;
    min-width: 90px;
    padding: 2px 4px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    font-size: 13px;
    color: var(--ink);
    outline: none;
  }
  .alias-in::placeholder {
    color: var(--ink-3);
  }
  .alias-in:hover {
    border-color: var(--line-soft);
  }
  .alias-in:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg);
  }
  .radios {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }
  .pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 2px 5px 2px 4.5px;
    border: 1px solid var(--line-soft);
    border-radius: 999px;
    font-size: 11px;
    color: var(--ink-2);
    cursor: pointer;
  }
  .pill input,
  .sw input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .pill .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--c);
  }
  .pill:has(input:checked) {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--c) 60%, transparent);
  }
  .pill:has(input:focus-visible),
  .sw:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .sw {
    position: relative;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    cursor: pointer;
  }
  .sw i {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--c);
  }
  .sw i.kind {
    background: transparent;
    box-shadow: inset 0 0 0 1.5px var(--c);
  }
  .sw:has(input:checked) {
    box-shadow: 0 0 0 1px var(--c);
  }
  .colophon-box {
    margin-top: 2px;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 1px;
    border: 1px solid var(--line-soft);
    border-radius: 3px;
    background: var(--line-soft);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 3.5%, transparent),
      0 1px 1px color-mix(in oklch, var(--shadow) 35%, transparent),
      0 10px 22px -16px color-mix(in oklch, var(--shadow) 80%, transparent);
    overflow: hidden;
  }
  :global(html[data-theme-id='utsuwa-light']) .colophon-box {
    border-color: var(--line);
    box-shadow:
      inset 0 1px 0 color-mix(in oklch, white 65%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 22%, transparent),
      0 10px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 0;
    padding: 4px 8px;
    background: color-mix(in oklch, var(--bg-raise) 48%, var(--bg));
    min-width: 0;
  }
  .field.wide {
    grid-column: 1 / -1;
  }
  .field label {
    font-size: 11px;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .field input,
  .field .ro {
    margin: 0 -4px;
    padding: 2px 4px;
    background: transparent;
    border: 1px solid transparent;
    border-radius: 3px;
    font-family: var(--serif);
    font-size: 14.5px;
    color: var(--ink);
    outline: none;
  }
  .field input:hover {
    border-color: var(--line-soft);
    background: var(--bg-raise);
  }
  .field .ro {
    resize: none;
    overflow: hidden;
    font-family: var(--serif);
    font-size: 14px;
    line-height: 1.48;
    color: var(--ink-2);
    white-space: pre-wrap;
  }
  .field .ro:focus-visible {
    border-color: var(--line);
  }
  .field input:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg);
  }
  .ondisk {
    font-size: 12px;
    color: var(--ink-3);
  }
  .ondisk summary {
    cursor: pointer;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    list-style: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .ondisk summary::before {
    content: '›';
    display: inline-block;
    transition: transform 0.15s;
  }
  .ondisk[open] summary::before {
    transform: rotate(90deg);
  }
  .ondisk summary:hover {
    color: var(--ink-2);
  }
  .disk-hint {
    margin: 6px 0 4px;
    font-size: 12px;
    color: var(--ink-3);
    line-height: 1.4;
  }
  .disk-path {
    display: block;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11.5px;
    color: var(--ink-2);
    background: var(--bg-rail);
    border: 1px solid var(--line-soft);
    border-radius: 4px;
    padding: 5px 8px;
    overflow-wrap: break-word;
  }
  .disk-seg {
    display: inline-block;
    max-width: 100%;
    overflow-wrap: anywhere;
  }
  .quiet {
    margin: 0;
    color: var(--ink-3);
    font-size: 13px;
  }
  .appears {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .ap {
    width: calc(100% + 12px);
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 -6px;
    padding: 3px 6px;
    border-radius: var(--radius-sm);
    text-align: left;
    color: var(--ink-2);
  }
  .ap:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .ap .t {
    flex: 1;
    min-width: 0;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-family: var(--serif);
    font-size: 14.5px;
    line-height: 1.32;
  }
  .m-meta {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .m-track {
    width: 20px;
    height: 3px;
    border-radius: 2px;
    background: var(--line-soft);
    overflow: hidden;
    display: flex;
    justify-content: flex-end;
  }
  .m-bar {
    display: block;
    height: 100%;
    border-radius: 2px;
    background: color-mix(in oklch, var(--c) 72%, transparent);
  }
  .ap .n {
    flex: none;
    min-width: 2.2ch;
    text-align: right;
    font-size: 11.5px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 2px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
    font-size: 12px;
    line-height: 1.4;
    white-space: nowrap;
  }
  .lead {
    margin-right: 4px;
    color: var(--ink-3);
  }
  .act {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: inherit;
    color: var(--ink-2);
  }
  .act :global(svg) {
    flex: none;
    color: var(--ink-3);
  }
  .act:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .note.link {
    flex-direction: row;
    align-items: center;
    justify-content: space-between;
  }
  .switch {
    position: relative;
    width: 28px;
    height: 16px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: transparent;
    transition:
      background-color 0.2s,
      border-color 0.2s;
  }
  .switch i {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--ink-3);
    transition: transform 0.2s var(--ease);
  }
  .switch[aria-checked='true'] {
    border-color: color-mix(in oklch, var(--fuji) 70%, transparent);
    background: color-mix(in oklch, var(--fuji) 22%, transparent);
  }
  .switch[aria-checked='true'] i {
    transform: translateX(12px);
    background: var(--fuji);
  }
  .switch:focus-visible,
  .rel:focus-visible,
  .fam:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .rels {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .rel {
    display: block;
    width: calc(100% + 12px);
    margin: 0 -6px;
    padding: 1px 6px;
    border-radius: var(--radius-sm);
    text-align: left;
    font-size: 14px;
    color: var(--ink-2);
  }
  .rel:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .fam {
    align-self: flex-start;
    margin-left: -6px;
  }
  @media (prefers-reduced-motion: reduce) {
    .summary,
    .switch,
    .switch i {
      transition: none;
    }
  }
</style>
