<script lang="ts">
  import { tick } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { isMobileOs } from '../../platform';
  import { glass } from '../../themes/glass.svelte';
  import { settings } from '../../stores/settings.svelte';
  import { cardLabel, problemText, themeName, themes, type ThemeCard } from '../../stores/themes.svelte';
  import { ui } from '../../stores/ui.svelte';
  import { BASE_TOKENS } from '../../themes/validate';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import ThemeSwatch from './ThemeSwatch.svelte';

  const uid = $props.id();
  let root = $state<HTMLElement | null>(null);

  const following = $derived(settings.theme === 'auto');
  const cards = $derived(themes.cards);
  const usable = $derived(cards.filter((c) => c.theme));
  const builtinCards = $derived(cards.filter((c) => c.source === 'builtin'));
  const communityCards = $derived(cards.filter((c) => c.source === 'community'));
  const checkedId = $derived(themes.current.id);
  let notesOpen = $state<Record<string, boolean>>({});

  const options = $derived<SelectOption[]>(
    usable.map((c) => {
      const th = c.theme!;
      const v = (n: string) => th.tokens[n] ?? BASE_TOKENS[th.base][n];
      return { value: th.id, label: themeName(th), swatch: [v('bg'), v('ink'), v('akari'), v('shu')].filter(Boolean) };
    }),
  );
  const slotOptions = (id: string) => (options.some((o) => o.value === id) ? options : [...options, { value: id, label: id, disabled: true }]);

  const missingName = $derived(themeName(themes.current));
  const glassReason = $derived(glass.wanted && !glass.live ? glass.reason : null);
  const lightPreview = $derived(themes.resolve({ ...settings.themeChoice, theme: 'auto' }, true).theme);
  const darkPreview = $derived(themes.resolve({ ...settings.themeChoice, theme: 'auto' }, false).theme);

  function setFollow(on: boolean) {
    settings.set('theme', on ? 'auto' : themes.current.id);
  }

  function choose(card: ThemeCard) {
    if (card.theme) settings.set('theme', card.theme.id);
  }

  async function copyThemeDir() {
    if (!themes.dir) return;
    try {
      if (!navigator.clipboard?.writeText) throw new Error('clipboard unavailable');
      await navigator.clipboard.writeText(themes.dir);
      ui.toast(t('settings.themeFolderCopied'), 'info', { key: 'theme-folder-copy' });
    } catch {
      ui.toast(t('settings.themeFolder', { dir: themes.dir }), 'info', { key: 'theme-folder-copy' });
    }
  }

  function onkeydown(e: KeyboardEvent, card: ThemeCard) {
    if (e.target !== e.currentTarget) return;
    const list = usable;
    const at = list.indexOf(card);
    const last = list.length - 1;
    const next =
      e.key === 'ArrowDown' || e.key === 'ArrowRight'
        ? at === last ? 0 : at + 1
        : e.key === 'ArrowUp' || e.key === 'ArrowLeft'
          ? at <= 0 ? last : at - 1
          : e.key === 'Home'
            ? 0
            : e.key === 'End'
              ? last
              : e.key === ' ' || e.key === 'Enter'
                ? at
                : -1;
    if (next < 0) return;
    e.preventDefault();
    const target = list[next];
    choose(target);
    const grid = (e.currentTarget as HTMLElement).closest('[role="radiogroup"]');
    grid?.querySelector<HTMLElement>(`[data-testid="theme-card"][data-key="${CSS.escape(target.key)}"]`)?.focus();
  }

  const isStop = (card: ThemeCard) => (usable.some((c) => c.theme!.id === checkedId) ? card.theme?.id === checkedId : card === usable[0]);

  function toggleNotes(e: MouseEvent, key: string) {
    e.stopPropagation();
    notesOpen = { ...notesOpen, [key]: !notesOpen[key] };
  }

  const communityEls = () => [...(root?.querySelectorAll<HTMLElement>('[data-testid="theme-card"][data-source="community"]') ?? [])];

  function remove(e: MouseEvent, card: ThemeCard) {
    e.stopPropagation();
    const at = communityEls().findIndex((el) => el.dataset.key === card.key);
    themes.confirmRemove(card, () => {
      const left = communityEls();
      const next = left[Math.min(Math.max(at, 0), left.length - 1)] ?? root?.querySelector<HTMLElement>('[data-testid="theme-add"]');
      next?.focus();
    });
  }

  $effect(() => {
    const key = themes.reveal;
    if (!key) return;
    void tick().then(() => {
      const el = root?.querySelector<HTMLElement>(`[data-testid="theme-card"][data-key="${CSS.escape(key)}"]`);
      if (!el) return;
      el.scrollIntoView({ block: 'nearest' });
      el.focus();
      themes.reveal = null;
    });
  });
</script>

<div class="theme" data-testid="settings-theme" role="group" aria-labelledby="{uid}-legend" bind:this={root}>
  <p class="legend" id="{uid}-legend">{t('settings.theme')}</p>
  <label class="choice check">
    <input type="checkbox" data-testid="theme-follow" checked={following} onchange={(e) => setFollow(e.currentTarget.checked)} />
    {t('settings.themeFollow')}
  </label>

  {#if following}
    <div class="slots">
      <div class="slot" class:live={settings.systemLight}>
        <ThemeSwatch theme={lightPreview} chosen={settings.systemLight} />
        <span class="slot-label" id="{uid}-for-light">{t('settings.themeForLight')}</span>
        <Select
          testid="theme-for-light"
          labelledby="{uid}-for-light"
          value={settings.themeLight}
          options={slotOptions(settings.themeLight)}
          hideTriggerSwatch
          onchange={(v) => settings.set('themeLight', v)}
        />
      </div>
      <div class="slot" class:live={!settings.systemLight}>
        <ThemeSwatch theme={darkPreview} chosen={!settings.systemLight} />
        <span class="slot-label" id="{uid}-for-dark">{t('settings.themeForDark')}</span>
        <Select
          testid="theme-for-dark"
          labelledby="{uid}-for-dark"
          value={settings.themeDark}
          options={slotOptions(settings.themeDark)}
          hideTriggerSwatch
          onchange={(v) => settings.set('themeDark', v)}
        />
      </div>
    </div>
  {:else}
    <div class="grid" role="radiogroup" aria-labelledby="{uid}-legend" data-testid="theme-grid">
      {#each builtinCards as c, i (c.key)}
        {@render card(c, i, true)}
      {/each}
      {#if communityCards.length}
        <p class="sub">{t('settings.themeCommunity')}</p>
        {#each communityCards as c, i (c.key)}
          {@render card(c, builtinCards.length + i, true)}
        {/each}
      {/if}
    </div>
  {/if}

  {#snippet card(c: ThemeCard, i: number, radio: boolean)}
    {@const name = cardLabel(c)}
    {@const open = !!notesOpen[c.key]}
    {@const described = [!c.theme ? `${uid}-c${i}-why` : '', c.theme && c.source === 'community' && c.theme.author ? `${uid}-c${i}-meta` : ''].filter(Boolean).join(' ')}
    <div class="cell" data-testid="theme-cell" data-key={c.key} data-disabled={c.theme ? undefined : 'true'}>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (only a radio gets tabindex 0; a listed group is -1, focused by script) -->
      <div
        role={radio ? 'radio' : 'group'}
        class="card"
        class:listed={!radio}
        class:tooled={c.source === 'community'}
        data-testid="theme-card"
        data-key={c.key}
        data-theme-id={c.theme?.id}
        data-file={c.file}
        data-base={c.theme?.base}
        data-source={c.source}
        data-state={c.state}
        aria-checked={radio ? !!c.theme && c.theme.id === checkedId : undefined}
        aria-disabled={c.theme ? undefined : 'true'}
        aria-labelledby="{uid}-c{i}-name"
        aria-describedby={described || undefined}
        tabindex={radio && c.theme && isStop(c) ? 0 : -1}
        onclick={radio ? () => choose(c) : undefined}
        onkeydown={radio ? (e) => onkeydown(e, c) : undefined}
      >
        <ThemeSwatch theme={c.theme} chosen={radio && !!c.theme && c.theme.id === checkedId} />
        <span class="name" id="{uid}-c{i}-name">{name}</span>
        {#if !c.theme}
          <span class="why" id="{uid}-c{i}-why">{t('settings.themeUnusable')}: {c.problems[0] ? problemText(c.problems[0]) : ''}</span>
        {:else if c.source === 'community' && c.theme.author}
          <span class="meta" id="{uid}-c{i}-meta">{t('settings.themeBy', { author: c.theme.author })}</span>
        {/if}
      </div>
      {#if c.source === 'community'}
        <span class="tools">
          {#if c.theme && c.problems.length}
            <button
              type="button"
              class="notes-toggle"
              data-testid="theme-card-notes"
              aria-expanded={open}
              aria-controls={open ? `${uid}-c${i}-notes` : undefined}
              onclick={(e) => toggleNotes(e, c.key)}>{t('settings.themeNotes', { n: c.problems.length })}</button
            >
          {/if}
          <button
            type="button"
            class="remove"
            data-testid="theme-card-remove"
            title={t('settings.themeRemove', { name })}
            aria-label={t('settings.themeRemove', { name })}
            onclick={(e) => remove(e, c)}
          >
            <Icon name="close" size={11} />
          </button>
        </span>
        {#if c.theme && c.problems.length && open}
          <ul class="notes" id="{uid}-c{i}-notes" data-testid="theme-notes">
            {#each c.problems as p, i (i)}
              <li data-testid="theme-note" data-code={p.code} data-key={p.key}>{problemText(p)}</li>
            {/each}
          </ul>
        {/if}
      {/if}
    </div>
  {/snippet}

  {#if following && communityCards.length}
    <div class="grid" role="group" aria-labelledby="{uid}-files" data-testid="theme-files">
      <p class="sub" id="{uid}-files">{t('settings.themeFiles')}</p>
      {#each communityCards as c, i (c.key)}
        {@render card(c, builtinCards.length + i, false)}
      {/each}
    </div>
  {/if}

  {#if themes.missing}
    <p class="note" data-testid="theme-missing">{t('settings.themeMissing', { id: themes.missing, name: missingName })}</p>
  {/if}
  {#if glassReason}
    <p class="note" data-testid="glass-note" data-reason={glassReason}>{t(`glass.${glassReason}` as MessageKey)}</p>
  {/if}

  {#if !isMobileOs()}
    <div class="files">
      <button type="button" class="add" data-testid="theme-add" onclick={() => void themes.add()}>{t('settings.themeAdd')}</button>
      {#if themes.dir}
        <details class="folder-box" data-testid="theme-folder-box">
          <summary class="folder-sum" data-testid="theme-folder-toggle">
            <span class="folder-chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
            <span>{t('settings.themeFolderToggle')}</span>
          </summary>
          <div class="folder-body">
            <p class="folder" data-testid="theme-folder">{t('settings.themeFolder', { dir: themes.dir })}</p>
            <button type="button" class="copy-dir" data-testid="theme-folder-copy" onclick={() => void copyThemeDir()}>{t('settings.themeFolderCopy')}</button>
          </div>
        </details>
      {/if}
    </div>
  {/if}
</div>

<style>
  .theme {
    margin: 0 0 14px;
  }
  .legend {
    margin: 0 0 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 0;
    color: var(--ink);
    cursor: pointer;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--ink-2);
    cursor: inherit;
  }
  .slots {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
    margin: 10px 0 6px;
  }
  @media (max-width: 360px) {
    .slots {
      grid-template-columns: 1fr;
    }
  }
  .slot {
    display: flex;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
    padding: 8px;
    border-radius: var(--radius-card);
    border: 1px solid var(--line-soft);
    background: var(--bg);
  }
  .slot.live {
    border-color: color-mix(in oklch, var(--akari) 55%, var(--line));
    background: var(--bg-raise);
  }
  .slot-label {
    font-size: 12px;
    color: var(--ink-2);
    line-height: 1.3;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 6px;
    margin: 10px 0 4px;
  }
  .sub {
    grid-column: 1 / -1;
    margin: 10px 0 0;
    font-size: var(--ui-small);
    color: var(--ink-3);
  }
  .cell {
    display: flex;
    flex-direction: column;
    min-width: 0;
    border-radius: 6px;
    transition: background 0.2s var(--ease);
  }
  .cell:not([data-disabled]):hover,
  .cell:has(> .card[aria-checked='true']) {
    background: var(--bg-raise);
  }
  .card {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
    padding: 6px 6px 7px;
    border-radius: 6px;
    cursor: pointer;
  }
  .card.tooled {
    padding-bottom: 5px;
  }
  .card[aria-disabled='true'],
  .card.listed {
    cursor: default;
  }
  .name {
    font-size: 13px;
    color: var(--ink);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta,
  .why {
    font-size: 12px;
    line-height: 1.35;
    color: var(--ink-3);
  }
  .tools {
    padding: 0 6px 7px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    min-height: 20px;
  }
  .notes-toggle {
    font-size: 12px;
    color: var(--ink-2);
    text-decoration: underline dotted;
    text-underline-offset: 3px;
  }
  .notes-toggle:hover {
    color: var(--ink);
  }
  .remove {
    width: 24px;
    height: 24px;
    margin-left: auto;
    border-radius: var(--radius-sm);
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .remove:hover {
    background: var(--bg-hover);
    color: var(--ink-2);
  }
  .notes {
    margin: 0;
    padding: 0 6px 7px 18px;
    font-size: 12px;
    line-height: 1.4;
    color: var(--ink-2);
  }
  .notes li + li {
    margin-top: 3px;
  }
  .note {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .files {
    margin-top: 12px;
  }
  .add {
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 13px;
    color: var(--ink-2);
  }
  .add:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .folder-box {
    margin-top: 8px;
  }
  .folder-sum {
    display: inline-flex;
    align-items: center;
    min-height: 28px;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-3);
    cursor: pointer;
    list-style: none;
  }
  .folder-sum::-webkit-details-marker {
    display: none;
  }
  .folder-chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    transition: transform 0.16s var(--ease);
  }
  .folder-box[open] .folder-chev {
    transform: rotate(90deg);
  }
  .folder-sum:hover {
    color: var(--ink-2);
  }
  .folder-sum:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .folder-body {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px 10px;
    margin-top: 6px;
    padding: 7px 10px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-card);
    background: var(--bg-drawer);
  }
  .folder {
    margin: 0;
    flex: 1 1 200px;
    font-size: 12px;
    color: var(--ink-3);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .copy-dir {
    flex: none;
    padding: 3px 9px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .copy-dir:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .copy-dir:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  @media (prefers-reduced-motion: reduce) {
    .cell {
      transition: none;
    }
  }
</style>
