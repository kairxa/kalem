<script lang="ts">
  import { tick, untrack } from 'svelte';
  import type { PublishHelp, SyncHelp } from '../../help/sync';
  import { getLocale, t, type MessageKey } from '../../i18n';
  import { LOCALES, LOCALE_CODES } from '../../i18n/locales';
  import type { CountUnit, SessionMode } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { project } from '../../stores/project.svelte';
  import { deskRoom, settingsRailRoom } from '../../stores/media.svelte';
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
  type GeneralSectionId = 'appearance' | 'writing' | 'packs' | 'margin' | 'targets' | 'startup';
  const MAX_TARGET = 4_294_967_295;
  const KALEM_URL = 'https://kalem.ink';

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let panel = $state<HTMLElement | null>(null);
  let invalid = $state<Record<TargetKey, boolean>>({ project: false, session: false });
  let targetDraft = $state<Record<TargetKey, string>>({ project: '', session: '' });
  let targetDirty = $state<Record<TargetKey, boolean>>({ project: false, session: false });
  let targetPendingVal: Record<TargetKey, number | null | undefined> = { project: undefined, session: undefined };
  let targetGen: Record<TargetKey, number> = { project: 0, session: 0 };
  let targetSaveGen: Record<TargetKey, number> = { project: 0, session: 0 };
  let lastTargetSession = -1;
  let targetSaved = $state<Record<TargetKey, boolean>>({ project: false, session: false });
  let savedTimers: Partial<Record<TargetKey, ReturnType<typeof setTimeout>>> = {};
  let retrySeq = $state(0);
  let activeJump = $state<GeneralSectionId>('appearance');
  let panelScrolled = $state(false);
  let packsLoaded = $state(0);

  const wide = $derived(settingsRailRoom.matches && !mobile.isCompact);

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
  const generalJumps: [GeneralSectionId, MessageKey][] = [
    ['appearance', 'settings.appearance'],
    ['writing', 'settings.writing'],
    ['packs', 'packs.heading'],
    ...(isMobileOs() ? ([['margin', 'margin.header']] as [GeneralSectionId, MessageKey][]) : []),
    ['targets', 'settings.targets'],
    ['startup', 'settings.startup'],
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
  const heading = $derived(page === 'help' ? t('settings.pageHelp') : t('settings.title'));

  const targets = $derived(project.info?.targets ?? null);
  const aiSection = $derived.by(() => {
    void retrySeq;
    return open && page === 'ai' ? aiHooks.settingsSection() : null;
  });
  const syncSection = $derived.by(() => {
    void retrySeq;
    return open && page === 'sync' ? syncHooks.settingsSection() : null;
  });
  const publishSection = $derived.by(() => {
    void retrySeq;
    return open && page === 'publish' ? publishHooks.settingsSection() : null;
  });
  const helpSection = $derived.by(() => {
    void retrySeq;
    return open && page === 'help'
      ? Promise.all([
          import('./HelpPage.svelte'),
          syncHooks.settingsLabel ? import('../../help/entries-sync.json').then((m) => m.default as SyncHelp) : null,
          publishHooks.settingsLabel ? import('../../help/entries-publish.json').then((m) => m.default as PublishHelp) : null,
        ])
      : null;
  });
  const edition = $derived(open ? aiHooks.editionLabel() : null);
  const packsSection = $derived.by(() => {
    void retrySeq;
    return open && page === 'general'
      ? import('./LanguagePacks.svelte').then((mod) => {
          void tick().then(() => {
            packsLoaded++;
          });
          return mod;
        })
      : null;
  });
  const updatesActive = $derived(!isMobileOs() && (update.status?.state ?? 'disabled') !== 'disabled');
  const covered = $derived(ui.hasViewModal || !!ui.confirm || ui.reportOpen);

  $effect(() => {
    const sess = project.session;
    const tInfo = targets;
    const switched = sess !== lastTargetSession;
    if (switched) {
      lastTargetSession = sess;
      targetDirty = { project: false, session: false };
      targetPendingVal = { project: undefined, session: undefined };
    }
    for (const key of ['project', 'session'] as const) {
      if (switched || !targetDirty[key]) {
        targetDraft[key] = tInfo?.[key] != null ? String(tInfo[key]) : '';
      }
    }
  });

  $effect(() => {
    if (!open || !sheet) return;
    const rawOpener = untrack(() => document.activeElement) as HTMLElement | null;
    const opener =
      rawOpener && rawOpener !== document.body
        ? rawOpener
        : (document.querySelector<HTMLElement>('[data-testid="settings-open"]') ??
          document.querySelector<HTMLElement>('[data-testid="contents-toggle"]'));
    untrack(() => {
      const tab = sheet?.querySelector<HTMLElement>(`[data-testid="settings-tab-${page}"]`);
      (tab ?? tabbables()[0])?.focus();
    });
    return () => {
      if (opener?.isConnected) opener.focus();
    };
  });

  $effect(() => {
    const current = page;
    panelScrolled = false;
    if (panel) panel.scrollTop = 0;
    if (!open || !sheet) return;
    void tick().then(() => {
      if (!open || !sheet) return;
      const tab = sheet.querySelector<HTMLElement>(`[data-testid="settings-tab-${current}"]`);
      tab?.scrollIntoView?.({ inline: 'nearest', block: 'nearest' });
      const active = document.activeElement;
      if (!active || active === document.body || !sheet.contains(active)) {
        tab?.focus();
      }
    });
  });

  let visibleJumps = new Set<GeneralSectionId>();

  $effect(() => {
    void packsLoaded;
    if (!open || page !== 'general' || !panel || typeof IntersectionObserver === 'undefined') return;
    const root = panel;
    const targetsMap = new Map<Element, GeneralSectionId>();
    const mapSpec: [string, GeneralSectionId][] = [
      ['[data-jump-section="appearance"]', 'appearance'],
      ['[data-testid="settings-writing"]', 'writing'],
      ['[data-testid="settings-language-packs"]', 'packs'],
      ['[data-testid="settings-mobile-margin"]', 'margin'],
      ['[data-jump-section="targets"]', 'targets'],
      ['[data-testid="settings-startup"]', 'startup'],
    ];
    for (const [sel, id] of mapSpec) {
      const el = root.querySelector(sel);
      const sec = el?.closest('section') ?? el;
      if (sec) targetsMap.set(sec, id);
    }
    if (!targetsMap.size) return;
    visibleJumps = new Set<GeneralSectionId>();
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          const id = targetsMap.get(e.target);
          if (!id) continue;
          if (e.isIntersecting) visibleJumps.add(id);
          else visibleJumps.delete(id);
        }
        if (root.scrollTop + root.clientHeight >= root.scrollHeight - 8) {
          activeJump = 'startup';
          return;
        }
        const first = generalJumps.find(([id]) => visibleJumps.has(id));
        if (first) activeJump = first[0];
      },
      { root, rootMargin: '-10% 0px -65% 0px', threshold: 0 },
    );
    for (const el of targetsMap.keys()) io.observe(el);
    return () => {
      io.disconnect();
      visibleJumps.clear();
    };
  });

  function jumpToSection(id: GeneralSectionId) {
    if (!panel) return;
    const sel =
      id === 'appearance'
        ? '[data-jump-section="appearance"]'
        : id === 'writing'
          ? '[data-testid="settings-writing"]'
          : id === 'packs'
            ? '[data-testid="settings-language-packs"]'
            : id === 'margin'
              ? '[data-testid="settings-mobile-margin"]'
              : id === 'targets'
                ? '[data-jump-section="targets"]'
                : '[data-testid="settings-startup"]';
    const target = panel.querySelector<HTMLElement>(sel);
    if (!target) return;
    activeJump = id;
    const reduced = typeof window !== 'undefined' && window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    target.scrollIntoView?.({ behavior: reduced ? 'auto' : 'smooth', block: 'start' });
  }

  function onPanelScroll() {
    if (!panel) return;
    panelScrolled = panel.scrollTop > 6;
    if (page === 'general' && panel.scrollHeight > panel.clientHeight + 8) {
      if (panel.scrollTop + panel.clientHeight >= panel.scrollHeight - 8) {
        activeJump = 'startup';
      } else if (activeJump === 'startup') {
        const first = generalJumps.find(([id]) => visibleJumps.has(id));
        if (first) activeJump = first[0];
      }
    }
  }

  function onTabKey(e: KeyboardEvent, i: number) {
    const n = pages.length;
    const next = wide ? e.key === 'ArrowDown' || e.key === 'ArrowRight' : e.key === 'ArrowRight';
    const prev = wide ? e.key === 'ArrowUp' || e.key === 'ArrowLeft' : e.key === 'ArrowLeft';
    const to = next ? (i + 1) % n : prev ? (i - 1 + n) % n : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : -1;
    if (to < 0) return;
    e.preventDefault();
    ui.settingsPage = pages[to][0];
    sheet?.querySelector<HTMLElement>(`[data-testid="settings-tab-${pages[to][0]}"]`)?.focus();
  }

  $effect(() => {
    if (!open) return;
    untrack(() => {
      invalid = { project: false, session: false };
      targetSaved = { project: false, session: false };
      void themes.load();
    });
    return () => {
      for (const timer of Object.values(savedTimers)) if (timer) clearTimeout(timer);
      savedTimers = {};
    };
  });

  function tabbables(): HTMLElement[] {
    if (!sheet) return [];
    const all = sheet.querySelectorAll<HTMLElement>('button, a[href], input, select, textarea, summary, [tabindex]:not([tabindex="-1"])');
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

  function flashSaved(key: TargetKey) {
    if (savedTimers[key]) clearTimeout(savedTimers[key]);
    targetSaved[key] = true;
    savedTimers[key] = setTimeout(() => {
      targetSaved[key] = false;
    }, 1800);
  }

  async function saveTarget(key: TargetKey, n: number | null) {
    if (!targets) return;
    const currentEffective = targetPendingVal[key] !== undefined ? targetPendingVal[key] : targets[key];
    if (currentEffective === n) {
      targetDirty[key] = false;
      return;
    }
    const session = project.session;
    const gen = ++targetGen[key];
    const saveGen = ++targetSaveGen[key];
    targetPendingVal[key] = n;
    const ok = await project.setTargets({ [key]: n });
    if (project.session !== session) return;
    if (targetSaveGen[key] === saveGen) targetPendingVal[key] = undefined;
    if (targetGen[key] !== gen) return;
    if (ok) {
      targetDirty[key] = false;
      targetDraft[key] = n != null ? String(n) : '';
      flashSaved(key);
    }
  }

  function commit(key: TargetKey, input: HTMLInputElement) {
    const raw = input.value.trim();
    targetDraft[key] = raw;
    targetDirty[key] = true;
    const n = raw === '' ? null : Number(raw);
    const ok = !input.validity.badInput && (n === null || (Number.isInteger(n) && n > 0 && n <= MAX_TARGET));
    invalid[key] = !ok;
    if (!ok) return;
    void saveTarget(key, n);
  }

  function clearTarget(key: TargetKey) {
    targetDraft[key] = '';
    targetDirty[key] = true;
    invalid[key] = false;
    void saveTarget(key, null);
  }

  function setUnit(unit: CountUnit) {
    if (targets && targets.unit !== unit) void project.setTargets({ unit });
  }

  async function copyKalemUrl() {
    try {
      await navigator.clipboard.writeText(KALEM_URL);
      ui.toast(t('settings.urlCopied', { url: KALEM_URL }), 'info', { key: 'settings-url-copy' });
    } catch (e) {
      ui.report(e);
    }
  }

  function openSyncHelp() {
    ui.helpQuery = getLocale() === 'id' ? 'cadangan' : 'backup';
    ui.settingsPage = 'help';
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
  $effect(() => {
    const p = packsSection;
    if (p) void p.then(undefined, (e: unknown) => ui.report(e));
  });
</script>

{#if open}
  <div class="scrim" class:clear={deskRoom.settingsDocked} role="presentation" data-testid="settings-scrim" inert={covered} onclick={() => !covered && onclose()}></div>
  <div
    class="sheet"
    class:wide
    role="dialog"
    data-chrome="sheet"
    aria-modal="true"
    aria-label={heading}
    tabindex="-1"
    data-testid="settings-sheet"
    inert={covered}
    bind:this={sheet}
    {onkeydown}
  >
    <div class="chrome" data-testid="settings-chrome">
      <div class="head">
        <h2>{heading}</h2>
        <button class="x" title={t('settings.close')} aria-label={t('settings.close')} data-testid="settings-close" onclick={onclose}>
          <Icon name="close" size={14} />
        </button>
      </div>
    </div>

    <div class="nav-band" class:rail={wide} data-testid="settings-nav-band">
      <div
        class="tabs"
        role="tablist"
        aria-orientation={wide ? 'vertical' : 'horizontal'}
        aria-label={t('settings.pages')}
        data-testid="settings-tabs"
      >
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

      {#if page === 'general'}
        <nav class="jump-nav" class:jump-strip={!wide} aria-label={t('settings.sections')} data-testid="settings-jump-nav">
          {#each generalJumps as [secId, labelKey] (secId)}
            <button
              type="button"
              class="jump-btn"
              aria-current={activeJump === secId ? 'true' : undefined}
              data-testid="settings-jump-{secId}"
              onclick={() => jumpToSection(secId)}
            >
              {t(labelKey)}
            </button>
          {/each}
        </nav>
      {/if}
    </div>

    <div
      class="panel"
      class:scrolled={panelScrolled}
      role="tabpanel"
      id="{uid}-panel"
      aria-labelledby="{uid}-tab-{page}"
      data-testid="settings-page"
      data-page={page}
      bind:this={panel}
      onscroll={onPanelScroll}
    >
      {#if page === 'general'}
        <section class="group" data-jump-section="appearance" aria-labelledby="{uid}-appearance">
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
        </section>

        <WritingSettings />

        {#if packsSection}
          {#await packsSection then mod}
            <mod.default />
          {:catch}
            <div class="load-err-wrap">
              <p class="load-error" role="alert" data-testid="settings-packs-error">{t('settings.aiLoadError')}</p>
              <button type="button" class="retry-btn" data-testid="settings-packs-retry" onclick={() => retrySeq++}>{t('settings.tryAgain')}</button>
            </div>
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

        <section class="group" data-jump-section="targets" aria-labelledby="{uid}-targets">
          <h3 class="label-caps" id="{uid}-targets">{t('settings.targets')}</h3>
          <label class="choice check">
            <input type="checkbox" data-testid="settings-show-targets" checked={settings.showTargets} onchange={(e) => settings.set('showTargets', e.currentTarget.checked)} />
            {t('settings.showTargets')}
          </label>
          {#if !settings.showTargets}
            <p class="hint" data-testid="settings-targets-hidden-note">{t('settings.targetsHiddenNote')}</p>
          {/if}
          <fieldset data-testid="settings-session">
            <legend>{t('settings.session')}</legend>
            {#each sessions as [value, key] (value)}
              <label class="choice">
                <input type="radio" name="{uid}-session" {value} checked={settings.sessionMode === value} onchange={() => settings.set('sessionMode', value)} />
                {t(key)}
              </label>
            {/each}
          </fieldset>

          <div class="project" class:off={!targets}>
            {#if project.info}
              <p class="book-scope" data-testid="settings-targets-book">{t('settings.targetsForBook', { title: project.info.title })}</p>
            {/if}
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
                <div class="field-top">
                  <label for="{uid}-{key}">{t(labelKey)}</label>
                  <span class="saved-tag" role="status" aria-live="polite" data-testid="settings-{key}-target-saved">
                    {targetSaved[key] ? t('settings.saved') : ''}
                  </span>
                </div>
                <div class="num-wrap">
                  <input
                    id="{uid}-{key}"
                    type="number"
                    min="1"
                    step="1"
                    inputmode="numeric"
                    data-testid="settings-{key}-target"
                    placeholder={t('settings.targetNone')}
                    value={targetDraft[key]}
                    disabled={!targets}
                    aria-invalid={invalid[key]}
                    aria-describedby={invalid[key] ? `${uid}-${key}-error` : undefined}
                    oninput={(e) => {
                      targetGen[key] += 1;
                      targetDirty[key] = true;
                      targetDraft[key] = e.currentTarget.value;
                    }}
                    onchange={(e) => commit(key, e.currentTarget)}
                  />
                  {#if targets && targetDraft[key].trim() !== ''}
                    <button
                      type="button"
                      class="clear-num"
                      aria-label={t('settings.clearTarget', { label: t(labelKey) })}
                      data-testid="settings-{key}-target-clear"
                      onclick={() => clearTarget(key)}
                    >
                      <Icon name="close" size={11} />
                    </button>
                  {/if}
                </div>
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

        <p class="scope-foot" data-testid="settings-device-scope">{t('settings.savedOnDevice')}</p>
      {:else if page === 'ai'}
        {#if aiSection}
          {#await aiSection then AiSection}
            <AiSection />
          {:catch}
            <div class="load-err-wrap">
              <p class="load-error" role="alert" data-testid="settings-ai-error">{t('settings.aiLoadError')}</p>
              <button type="button" class="retry-btn" data-testid="settings-ai-retry" onclick={() => retrySeq++}>{t('settings.tryAgain')}</button>
            </div>
          {/await}
        {/if}
      {:else if page === 'sync'}
        {#if syncSection}
          {#await syncSection then SyncSection}
            <SyncSection />
          {:catch}
            <div class="load-err-wrap">
              <p class="load-error" role="alert" data-testid="settings-sync-error">{t('settings.aiLoadError')}</p>
              <button type="button" class="retry-btn" data-testid="settings-sync-retry" onclick={() => retrySeq++}>{t('settings.tryAgain')}</button>
            </div>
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
            <p class="hint sync-more">
              {t('settings.syncSoonMore')}
              <button
                type="button"
                class="url-copy"
                title={t('settings.copyUrl', { url: KALEM_URL })}
                aria-label={t('settings.copyUrl', { url: KALEM_URL })}
                data-testid="settings-sync-copy-url"
                onclick={() => void copyKalemUrl()}
              >
                {KALEM_URL}
              </button>
            </p>
            <div class="sync-acts">
              <button type="button" class="retry-btn" data-testid="settings-sync-help" onclick={openSyncHelp}>
                {t('settings.syncSoonHelp')}
              </button>
            </div>
          </section>
        {/if}
      {:else if page === 'publish'}
        {#if publishSection}
          {#await publishSection then PublishSection}
            <PublishSection />
          {:catch}
            <div class="load-err-wrap">
              <p class="load-error" role="alert" data-testid="settings-publish-error">{t('settings.aiLoadError')}</p>
              <button type="button" class="retry-btn" data-testid="settings-publish-retry" onclick={() => retrySeq++}>{t('settings.tryAgain')}</button>
            </div>
          {/await}
        {/if}
      {:else if page === 'help'}
        {#if helpSection}
          {#await helpSection then [{ default: HelpPage }, syncHelp, publishHelp]}
            <HelpPage {onclose} {syncHelp} {publishHelp} />
          {:catch}
            <div class="load-err-wrap">
              <p class="load-error" role="alert" data-testid="settings-help-error">{t('help.loadError')}</p>
              <button type="button" class="retry-btn" data-testid="settings-help-retry" onclick={() => retrySeq++}>{t('settings.tryAgain')}</button>
            </div>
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
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto auto minmax(0, 1fr);
    overflow: clip;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.32s var(--ease);
  }
  .sheet.wide {
    width: min(560px, 100vw);
    grid-template-columns: 156px minmax(0, 1fr);
    grid-template-rows: auto minmax(0, 1fr);
  }
  @media (max-width: 480px) {
    .sheet {
      width: 100vw;
      border-left: 0;
    }
  }
  .chrome {
    grid-column: 1 / -1;
    grid-row: 1;
    padding: 12px 22px 0;
    background: var(--bg-drawer);
  }
  .sheet.wide .chrome {
    border-bottom: 1px solid var(--line-soft);
    padding-bottom: 8px;
  }
  :global(:root[data-glass='on']) .chrome,
  :global(:root[data-glass='on']) .nav-band {
    background: transparent;
  }
  .nav-band {
    grid-column: 1 / -1;
    grid-row: 2;
    padding: 0 22px;
    background: var(--bg-drawer);
    border-bottom: 1px solid var(--line-soft);
    min-width: 0;
  }
  .nav-band.rail {
    grid-column: 1;
    grid-row: 2;
    padding: 12px 10px 24px;
    border-bottom: 0;
    border-right: 1px solid var(--line-soft);
    overflow-y: auto;
    scrollbar-width: thin;
  }
  .panel {
    grid-column: 1 / -1;
    grid-row: 3;
    position: relative;
    min-height: 0;
    overflow-y: auto;
    padding: 0 22px 32px;
    scrollbar-width: thin;
  }
  .sheet.wide .panel {
    grid-column: 2;
    grid-row: 2;
    padding: 0 24px 36px;
  }
  .panel.scrolled {
    mask-image: linear-gradient(to bottom, transparent 0, currentColor 16px, currentColor 100%);
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, currentColor 16px, currentColor 100%);
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: 4px 0 10px;
  }
  .sheet.wide .head {
    padding: 4px 0 4px;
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
    flex-wrap: nowrap;
    gap: 16px;
    overflow-x: auto;
    scrollbar-width: none;
    white-space: nowrap;
  }
  .tabs::-webkit-scrollbar,
  .jump-strip::-webkit-scrollbar {
    display: none;
  }
  .tabs button {
    position: relative;
    flex: none;
    padding: 6px 0 9px;
    font-size: 13px;
    color: var(--ink-3);
    white-space: nowrap;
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
    bottom: 0;
    height: 1.5px;
    background: var(--akari);
  }
  .nav-band.rail .tabs {
    flex-direction: column;
    gap: 2px;
    overflow-x: visible;
  }
  .nav-band.rail .tabs button {
    width: 100%;
    text-align: left;
    padding: 7px 10px 7px 12px;
    border-radius: var(--radius-btn);
    color: var(--ink-2);
  }
  .nav-band.rail .tabs button:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .nav-band.rail .tabs button[aria-selected='true'] {
    background: var(--bg-raise);
    color: var(--ink);
    font-weight: 500;
  }
  .nav-band.rail .tabs button[aria-selected='true']::after {
    display: none;
  }
  .nav-band.rail .tabs button[aria-selected='true']::before {
    content: '';
    position: absolute;
    left: 2px;
    top: 6px;
    bottom: 6px;
    width: 2px;
    border-radius: 1px;
    background: var(--akari);
  }
  .jump-nav {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-top: 12px;
    padding-top: 10px;
    border-top: 1px solid var(--line-soft);
  }
  .jump-nav.jump-strip {
    flex-direction: row;
    flex-wrap: nowrap;
    gap: 6px;
    margin-top: 0;
    padding: 6px 0 8px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .jump-btn {
    flex: none;
    padding: 5px 10px 5px 14px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-3);
    text-align: left;
    white-space: nowrap;
  }
  .jump-strip .jump-btn {
    padding: 3px 9px;
    border: 1px solid var(--line-soft);
    background: var(--bg);
  }
  .jump-btn:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .jump-btn[aria-current='true'] {
    color: var(--ink);
    font-weight: 500;
  }
  .jump-strip .jump-btn[aria-current='true'] {
    border-color: color-mix(in oklch, var(--akari) 55%, var(--line));
    background: var(--bg-raise);
  }
  .panel > :global(.group) {
    scroll-margin-top: 18px;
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
    accent-color: var(--ink-2);
    cursor: inherit;
  }
  .book-scope {
    margin: 0 0 12px;
    font-size: 12px;
    color: var(--ink-2);
    font-weight: 500;
  }
  .field {
    display: flex;
    flex-direction: column;
    margin: 0 0 14px;
  }
  .field-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }
  .saved-tag {
    font-size: 12px;
    color: var(--ink-3);
    min-height: 16px;
  }
  .num-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    width: 156px;
  }
  .field input {
    width: 100%;
    padding: 5px 28px 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font-variant-numeric: tabular-nums;
    appearance: textfield;
    -moz-appearance: textfield;
  }
  .field input::-webkit-outer-spin-button,
  .field input::-webkit-inner-spin-button {
    -webkit-appearance: none;
    margin: 0;
  }
  .field input::placeholder {
    color: var(--ink-3);
  }
  .field input[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .clear-num {
    position: absolute;
    right: 3px;
    width: 24px;
    height: 24px;
    border-radius: var(--radius-sm);
    display: grid;
    place-items: center;
    color: var(--ink-3);
  }
  .clear-num:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .error {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--shu);
  }
  .load-err-wrap {
    padding: 18px 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }
  .load-error {
    margin: 0;
    font-size: 13px;
    color: var(--shu);
  }
  .retry-btn {
    padding: 5px 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    font-size: 13px;
    color: var(--ink-2);
  }
  .retry-btn:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .hint {
    margin: 0 0 14px;
    font-size: 12px;
    color: var(--ink-3);
  }
  .scope-foot {
    margin: 8px 0 0;
    padding-top: 14px;
    border-top: 1px solid var(--line-soft);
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
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: 3px;
    font-family: var(--sans);
    font-size: 12px;
    line-height: 1.3;
    color: var(--ink-2);
    vertical-align: 1px;
  }
  .sync-copy {
    margin: 0 0 12px;
    font-size: 13px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .sync-more {
    margin-top: 2px;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px;
  }
  .url-copy {
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--bg);
    font-size: 12px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
  }
  .url-copy:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .sync-acts {
    margin-top: 6px;
  }
  .project {
    margin-top: 6px;
    padding-top: 16px;
    border-top: 1px solid var(--line-soft);
  }
  .project.off fieldset,
  .project.off legend,
  .project.off .choice,
  .project.off .field label {
    color: var(--ink-3);
  }
  .project.off .choice,
  .project.off .field input {
    cursor: not-allowed;
  }
  .project.off .field input {
    background: var(--bg-drawer);
    color: var(--ink-3);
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
