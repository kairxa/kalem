<script lang="ts">
  import { tick, untrack } from 'svelte';
  import type { PublishHelp, SyncHelp } from '../../help/sync';
  import { t, type MessageKey } from '../../i18n';
  import { LOCALES, LOCALE_CODES } from '../../i18n/locales';
  import type { CountUnit, SessionMode } from '../../ipc';
  import { project } from '../../stores/project.svelte';
  import { deskRoom } from '../../stores/media.svelte';
  import { settings, type Settings } from '../../stores/settings.svelte';
  import { themes } from '../../stores/themes.svelte';
  import { ui, type SettingsPage } from '../../stores/ui.svelte';
  import { update } from '../../update/update.svelte';
  import { isMobileOs } from '../../platform';
  import Icon from '../ui/Icon.svelte';
  import AboutSources from './AboutSources.svelte';
  import UpdatesSection from './UpdatesSection.svelte';
  import { aiHooks } from '$kalem-ai';
  import { syncHooks } from '../../sync/hooks';
  import { publishHooks } from '../../publish/hooks';
  import ThemePicker from './ThemePicker.svelte';
  import WritingSettings from './WritingSettings.svelte';
  import { trapSheetTab } from '../ui/sheet';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  type TargetKey = 'project' | 'session';
  const MAX_TARGET = 4_294_967_295;
  const KALEM_URL = 'https://kalem.ink';

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let panel = $state<HTMLElement | null>(null);
  let invalid = $state<Record<TargetKey, boolean>>({ project: false, session: false });

  const languages: [Settings['locale'], MessageKey][] = [
    ['auto', 'settings.languageAuto'],
    ...LOCALE_CODES.map((c): [Settings['locale'], MessageKey] => [c, LOCALES[c].settingsKey]),
  ];
  const units: [CountUnit, MessageKey][] = [
    ['words', 'settings.unitWords'],
    ['chars', 'settings.unitChars'],
  ];
  const sessions: [SessionMode, MessageKey][] = [
    ['app_opened', 'settings.sessionAppOpened'],
    ['midnight', 'settings.sessionMidnight'],
  ];
  const targetFields: [TargetKey, MessageKey][] = [
    ['project', 'settings.projectTarget'],
    ['session', 'settings.sessionTarget'],
  ];

  const pages = $derived<[SettingsPage, string][]>([
    ['general', t('settings.pageGeneral')],
    ...(aiHooks.settingsLabel ? ([['ai', aiHooks.settingsLabel]] as [SettingsPage, string][]) : []),
    ['sync', syncHooks.settingsLabel ?? t('settings.pageSync')],
    ...(publishHooks.settingsLabel ? ([['publish', publishHooks.settingsLabel]] as [SettingsPage, string][]) : []),
    ['help', t('settings.pageHelp')],
    ['about', t('settings.pageAbout')],
  ]);
  const page = $derived<SettingsPage>(pages.some(([id]) => id === ui.settingsPage) ? ui.settingsPage : 'general');

  const targets = $derived(project.info?.targets ?? null);
  const aiSection = $derived(open && page === 'ai' ? aiHooks.settingsSection() : null);
  const syncSection = $derived(open && page === 'sync' ? syncHooks.settingsSection() : null);
  const publishSection = $derived(open && page === 'publish' ? publishHooks.settingsSection() : null);
  const helpSection = $derived(open && page === 'help' ? Promise.all([
    import('./HelpPage.svelte'),
    syncHooks.settingsLabel ? import('../../help/entries-sync.json').then((m) => m.default as SyncHelp) : null,
    publishHooks.settingsLabel ? import('../../help/entries-publish.json').then((m) => m.default as PublishHelp) : null,
  ]) : null);
  const edition = $derived(open ? aiHooks.editionLabel() : null);
  const packsSection = $derived(open && page === 'general' ? import('./LanguagePacks.svelte') : null);
  const updatesActive = $derived(!isMobileOs() && (update.status?.state ?? 'disabled') !== 'disabled');
  const covered = $derived(ui.hasViewModal || !!ui.confirm || ui.reportOpen);

  $effect(() => {
    if (!open || !sheet) return;
    const rawOpener = untrack(() => document.activeElement) as HTMLElement | null;
    const opener =
      rawOpener && rawOpener !== document.body
        ? rawOpener
        : (document.querySelector<HTMLElement>('[data-testid="settings-open"]') ??
          document.querySelector<HTMLElement>('[data-testid="contents-toggle"]'));
    untrack(() => tabbables()[0]?.focus());
    return () => {
      if (opener?.isConnected) opener.focus();
    };
  });

  $effect(() => {
    const current = page;
    if (panel) panel.scrollTop = 0;
    if (!open || !sheet) return;
    void tick().then(() => {
      if (!open || !sheet) return;
      const active = document.activeElement;
      if (!active || active === document.body || !sheet.contains(active)) {
        sheet.querySelector<HTMLElement>(`[data-testid="settings-tab-${current}"]`)?.focus();
      }
    });
  });

  function onTabKey(e: KeyboardEvent, i: number) {
    const n = pages.length;
    const to = e.key === 'ArrowRight' ? (i + 1) % n : e.key === 'ArrowLeft' ? (i - 1 + n) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    ui.settingsPage = pages[to][0];
    sheet?.querySelector<HTMLElement>(`[data-testid="settings-tab-${pages[to][0]}"]`)?.focus();
  }

  $effect(() => {
    if (!open) return;
    untrack(() => {
      invalid = { project: false, session: false };
      void themes.load();
    });
  });

  function tabbables(): HTMLElement[] {
    if (!sheet) return [];
    const all = sheet.querySelectorAll<HTMLElement>('button, input, select, textarea, summary, [tabindex]:not([tabindex="-1"])');
    return [...all].filter((el) => {
      if (el.matches(':disabled')) return false;
      if (el.getAttribute('tabindex') === '-1') return false;
      const closed = el.closest('details:not([open])');
      if (closed && el.closest('summary')?.parentElement !== closed) return false;
      if (el instanceof HTMLInputElement && el.type === 'radio') {
        const group = sheet!.querySelectorAll<HTMLInputElement>(`input[type="radio"][name="${el.name}"]`);
        const checked = [...group].find((r) => r.checked);
        return checked ? el === checked : el === group[0];
      }
      return true;
    });
  }

  function onkeydown(e: KeyboardEvent) {
    if (covered) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key !== 'Tab') return;
    trapSheetTab(e, sheet, tabbables());
  }

  function commit(key: TargetKey, input: HTMLInputElement) {
    const raw = input.value.trim();
    const n = raw === '' ? null : Number(raw);
    const ok = !input.validity.badInput && (n === null || (Number.isInteger(n) && n > 0 && n <= MAX_TARGET));
    invalid[key] = !ok;
    if (!ok || !targets || targets[key] === n) return;
    void project.setTargets({ [key]: n });
  }

  function setUnit(unit: CountUnit) {
    if (targets && targets.unit !== unit) void project.setTargets({ unit });
  }

  $effect(() => {
    const p = aiSection;
    if (p) void p.then(undefined, (e: unknown) => ui.report(e));
  });
  $effect(() => {
    const p = syncSection;
    if (p) void p.then(undefined, (e: unknown) => ui.report(e));
  });
  $effect(() => {
    const p = publishSection;
    if (p) void p.then(undefined, (e: unknown) => ui.report(e));
  });
  $effect(() => {
    const p = helpSection;
    if (p) void p.then(undefined, (e: unknown) => ui.report(e));
  });
</script>

{#if open}
  <div class="scrim" class:clear={deskRoom.settingsDocked} role="presentation" data-testid="settings-scrim" inert={covered} onclick={() => !covered && onclose()}></div>
  <div
    class="sheet"
    role="dialog" data-chrome="sheet"
    aria-modal="true"
    aria-label={t('settings.title')}
    tabindex="-1"
    data-testid="settings-sheet"
    inert={covered}
    bind:this={sheet}
    {onkeydown}
  >
    <div class="chrome" data-testid="settings-chrome">
      <div class="head">
        <h2>{t('settings.title')}</h2>
        <button class="x" title={t('settings.close')} aria-label={t('settings.close')} data-testid="settings-close" onclick={onclose}>
          <Icon name="close" size={14} />
        </button>
      </div>

      <div class="tabs" role="tablist" aria-label={t('settings.pages')} data-testid="settings-tabs">
        {#each pages as [id, label], i (id)}
          <button
            type="button"
            role="tab"
            id="{uid}-tab-{id}"
            aria-selected={page === id}
            aria-controls="{uid}-panel"
            tabindex={page === id ? 0 : -1}
            data-testid="settings-tab-{id}"
            onclick={() => (ui.settingsPage = id)}
            onkeydown={(e) => onTabKey(e, i)}
          >
            {label}
          </button>
        {/each}
      </div>
    </div>

    <div class="panel" role="tabpanel" id="{uid}-panel" aria-labelledby="{uid}-tab-{page}" tabindex={page === 'sync' && !syncSection ? 0 : undefined} data-testid="settings-page" data-page={page} bind:this={panel}>
      {#if page === 'general'}
        <section class="group" aria-labelledby="{uid}-appearance">
          <h3 class="label-caps" id="{uid}-appearance">{t('settings.appearance')}</h3>
          <ThemePicker />
          <fieldset data-testid="settings-language">
            <legend>{t('settings.language')}</legend>
            {#each languages as [value, key] (value)}
              <label class="choice">
                <input type="radio" name="{uid}-language" {value} checked={settings.locale === value} onchange={() => settings.set('locale', value)} />
                {t(key)}
              </label>
            {/each}
          </fieldset>
          <p class="hint">{t('settings.savedOnDevice')}</p>
        </section>

        <WritingSettings />

        {#if packsSection}
          {#await packsSection then mod}
            <mod.default />
          {/await}
        {/if}

        {#if isMobileOs()}
          <section class="group" aria-labelledby="{uid}-mobile-margin" data-testid="settings-mobile-margin">
            <h3 class="label-caps" id="{uid}-mobile-margin">{t('margin.header')}</h3>
            <label class="choice check">
              <input
                type="checkbox"
                data-testid="settings-notes-inline"
                checked={settings.notesInline}
                onchange={(e) => settings.set('notesInline', e.currentTarget.checked)}
              />
              {t('mobile.notesInline')}
            </label>
            <p class="hint">{t('mobile.notesInlineHint')}</p>
          </section>
        {/if}

        <section class="group" aria-labelledby="{uid}-targets">
          <h3 class="label-caps" id="{uid}-targets">{t('settings.targets')}</h3>
          <label class="choice check">
            <input type="checkbox" data-testid="settings-show-targets" checked={settings.showTargets} onchange={(e) => settings.set('showTargets', e.currentTarget.checked)} />
            {t('settings.showTargets')}
          </label>
          <fieldset data-testid="settings-session">
            <legend>{t('settings.session')}</legend>
            {#each sessions as [value, key] (value)}
              <label class="choice">
                <input type="radio" name="{uid}-session" {value} checked={settings.sessionMode === value} onchange={() => settings.set('sessionMode', value)} />
                {t(key)}
              </label>
            {/each}
          </fieldset>
          <p class="hint">{t('settings.savedOnDevice')}</p>

          <div class="project" class:off={!targets}>
            <fieldset data-testid="settings-unit" disabled={!targets}>
              <legend>{t('settings.unit')}</legend>
              {#each units as [value, key] (value)}
                <label class="choice">
                  <input type="radio" name="{uid}-unit" {value} checked={(targets?.unit ?? 'words') === value} onchange={() => setUnit(value)} />
                  {t(key)}
                </label>
              {/each}
            </fieldset>
            {#each targetFields as [key, labelKey] (key)}
              <div class="field">
                <label for="{uid}-{key}">{t(labelKey)}</label>
                <input
                  id="{uid}-{key}"
                  type="number"
                  min="1"
                  step="1"
                  inputmode="numeric"
                  data-testid="settings-{key}-target"
                  placeholder={t('settings.targetNone')}
                  value={targets?.[key] ?? ''}
                  disabled={!targets}
                  aria-invalid={invalid[key]}
                  aria-describedby={invalid[key] ? `${uid}-${key}-error` : undefined}
                  onchange={(e) => commit(key, e.currentTarget)}
                />
                {#if invalid[key]}
                  <p class="error" id="{uid}-{key}-error" data-testid="settings-{key}-target-error">{t('settings.targetInvalid')}</p>
                {/if}
              </div>
            {/each}
            <p class="hint" data-testid="settings-targets-hint">{t(targets ? 'settings.savedInProject' : 'settings.projectOnly')}</p>
          </div>
        </section>

        <section class="group" aria-labelledby="{uid}-startup" data-testid="settings-startup">
          <h3 class="label-caps" id="{uid}-startup">{t('settings.startup')}</h3>
          <label class="choice check">
            <input type="checkbox" data-testid="settings-reopen-last" checked={settings.reopenLast} onchange={(e) => settings.set('reopenLast', e.currentTarget.checked)} />
            {t('settings.reopenLast')}
          </label>
          <p class="hint">{t('settings.reopenLastHint')}</p>
        </section>
      {:else if page === 'ai'}
        {#if aiSection}
          {#await aiSection then AiSection}
            <AiSection />
          {:catch}
            <p class="load-error" role="alert" data-testid="settings-ai-error">{t('settings.aiLoadError')}</p>
          {/await}
        {/if}
      {:else if page === 'sync'}
        {#if syncSection}
          {#await syncSection then SyncSection}
            <SyncSection />
          {:catch}
            <p class="load-error" role="alert" data-testid="settings-sync-error">{t('settings.aiLoadError')}</p>
          {/await}
        {:else}
          <section class="group" aria-labelledby="{uid}-sync-soon" data-testid="settings-sync-coming-soon">
            <h3 class="label-caps" id="{uid}-sync-soon">{t('settings.pageSync')}</h3>
            <p class="sync-title">
              {t('settings.syncSoonName')}
              <span class="pill" data-testid="settings-sync-soon-pill">{t('settings.syncSoonBadge')}</span>
            </p>
            <p class="sync-copy">{t('settings.syncSoonBody')}</p>
            <p class="sync-copy">{t('settings.syncSoonToday')}</p>
            <p class="hint sync-more">{t('settings.syncSoonMore')} <span class="url">{KALEM_URL}</span></p>
          </section>
        {/if}
      {:else if page === 'publish'}
        {#if publishSection}
          {#await publishSection then PublishSection}
            <PublishSection />
          {:catch}
            <p class="load-error" role="alert" data-testid="settings-publish-error">{t('settings.aiLoadError')}</p>
          {/await}
        {/if}
      {:else if page === 'help'}
        {#if helpSection}
          {#await helpSection then [{ default: HelpPage }, syncHelp, publishHelp]}
            <HelpPage {onclose} {syncHelp} {publishHelp} />
          {:catch}
            <p class="load-error" role="alert" data-testid="settings-help-error">{t('help.loadError')}</p>
          {/await}
        {/if}
      {:else}
        {#if updatesActive}
          <UpdatesSection />
          <AboutSources {edition} />
        {:else if !isMobileOs()}
          <AboutSources {edition} />
          <UpdatesSection />
        {:else}
          <AboutSources {edition} />
        {/if}
      {/if}
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in srgb, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.24s var(--ease);
  }
  .scrim.clear {
    background: transparent;
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(380px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: clip;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.32s var(--ease);
  }
  .chrome {
    flex: none;
    padding: 12px 22px 0;
    background: var(--bg-drawer);
    border-bottom: 1px solid var(--line-soft);
  }
  :global(:root[data-glass='on']) .chrome {
    background: transparent;
  }
  .panel {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 22px 32px;
    scrollbar-width: thin;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: 4px 0 14px;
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
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    align-self: center;
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .tabs {
    display: flex;
    gap: 18px;
  }
  .tabs button {
    position: relative;
    padding: 6px 0 9px;
    font-size: 13px;
    color: var(--ink-3);
  }
  .tabs button:hover {
    color: var(--ink-2);
  }
  .tabs button[aria-selected='true'] {
    color: var(--ink);
  }
  .tabs button[aria-selected='true']::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 1.5px;
    background: var(--akari);
  }
  .panel > :global(.group:first-child) {
    border-top: 0;
  }
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h3 {
    margin: 0 0 14px;
    font-weight: 400;
  }
  fieldset {
    border: 0;
    margin: 0 0 14px;
    padding: 0;
    min-width: 0;
  }
  legend,
  .field label {
    padding: 0;
    margin-bottom: 6px;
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
  .choice.check {
    margin-bottom: 14px;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--akari);
    cursor: inherit;
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 14px;
  }
  .field input {
    width: 140px;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
  }
  .field input::placeholder {
    color: var(--ink-3);
  }
  .field input[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--shu);
  }
  .load-error {
    margin: 18px 0 8px;
    font-size: 13px;
    color: var(--shu);
  }
  .hint {
    margin: 0 0 14px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .panel:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -4px;
  }
  .sync-title {
    margin: 0 0 12px;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .pill {
    margin-left: 6px;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: 3px;
    font-family: var(--sans);
    font-size: 10px;
    line-height: 15px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
    vertical-align: 2px;
  }
  .sync-copy {
    margin: 0 0 12px;
    font-size: 13px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .sync-more {
    margin-top: 2px;
  }
  .url {
    font-size: 12px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
    user-select: text;
  }
  .project {
    margin-top: 6px;
    padding-top: 16px;
    border-top: 1px solid var(--line-soft);
  }
  .project.off .choice,
  .project.off .field input {
    cursor: not-allowed;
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
  }
</style>
