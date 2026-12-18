<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { open } from '../../ipc/dialog';
  import { getLocale, t } from '../../i18n';
  import type { PackFailure, PackId, PackInfo } from '../../ipc';
  import { mobile } from '../../mobile/hooks.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { packs } from '../../stores/packs.svelte';
  import { sizeText } from '../../stores/research.svelte';
  import { settings, type GrammarDialect, type GrammarPreset } from '../../stores/settings.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';

  const uid = $props.id();

  function ruleLabel(rule: string): string {
    if (rule === 'AnA') return t('grammar.ruleAnA');
    if (rule === 'SpellCheck') return t('grammar.kindSpelling');
    if (rule === 'RepeatedWords') return t('grammar.ruleRepeated');
    if (rule === 'LongSentences') return t('grammar.ruleLongSentence');
    if (rule === 'SentenceCapitalization') return t('grammar.ruleCapitalize');
    if (rule === 'Spaces') return t('grammar.ruleSpaces');
    if (rule === 'UnclosedQuotes') return t('grammar.ruleUnclosedQuotes');
    if (rule === 'WrongQuotes') return t('grammar.ruleWrongQuotes');
    if (rule === 'VeryStyle') return t('grammar.ruleVeryStyle');
    if (rule === 'IdKataBaku') return t('grammar.ruleIdKataBaku');
    if (rule === 'IdDiPrefix') return t('grammar.ruleIdDiPrefix');
    if (rule === 'IdPleonasm') return t('grammar.ruleIdPleonasm');
    if (rule === 'IdDialoguePunct') return t('grammar.ruleIdDialoguePunct');
    if (rule === 'IdCrutchWord') return t('grammar.ruleIdCrutchWord');
    if (rule === 'IdRepeatedWord') return t('grammar.ruleIdRepeatedWord');
    if (rule === 'IdEchoWord') return t('grammar.ruleIdEchoWord');
    const spaced = rule.replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase();
    return spaced ? spaced[0].toUpperCase() + spaced.slice(1) : rule;
  }

  const dialectOptions = $derived([
    { value: 'american', label: t('packs.dialectUs') },
    { value: 'british', label: t('packs.dialectUk') },
    { value: 'canadian', label: t('packs.dialectCa') },
    { value: 'australian', label: t('packs.dialectAu') },
  ]);

  const presetOptions = $derived([
    { value: 'fiction', label: t('packs.presetFiction') },
    { value: 'standard', label: t('packs.presetStandard') },
  ]);

  onMount(() => {
    void packs.start();
  });

  function formatMb(bytes: number | null): string {
    if (!bytes) return '';
    return sizeText(bytes);
  }

  function failureText(f: PackFailure): string {
    if (f === 'offline') return t('packs.failOffline');
    if (f === 'bad_signature') return t('packs.failSignature');
    if (f === 'bad_manifest' || f === 'invalid_pack') return t('packs.failInvalid');
    if (f === 'server') return t('packs.failServer');
    return t('packs.failDownload');
  }

  function stateLine(info: PackInfo | null, fallbackMb: string): string {
    if (!info || info.state === 'not_installed') {
      return t('packs.notInstalled', { size: formatMb(info?.download_bytes ?? null) || fallbackMb });
    }
    if (info.state === 'downloading') {
      const done = info.progress?.downloaded ?? 0;
      const total = info.progress?.total ?? info.download_bytes ?? null;
      if (total && total > 0) {
        return t('packs.downloadingPct', { pct: Math.min(100, Math.round((done / total) * 100)) });
      }
      return t('packs.downloading');
    }
    if (info.state === 'failed' && info.failure) {
      return failureText(info.failure);
    }
    const ver = info.version ? `v${info.version}` : '';
    const sz = formatMb(info.installed_bytes);
    return t('packs.installed', { detail: [ver, sz].filter(Boolean).join(' · ') });
  }

  async function importFromFile(id: PackId): Promise<void> {
    const picked = await open({
      title: t('packs.importTitle'),
      filters: [{ name: t('packs.zipFilter'), extensions: ['zip'] }],
    });
    if (typeof picked === 'string' && picked) {
      await packs.importLocal(id, picked);
    }
  }

  function confirmRemovePack(id: PackId, name: string): void {
    ui.confirm = {
      title: t('packs.removeConfirmTitle', { name }),
      items: [],
      more: 0,
      note: t('packs.removeConfirmNote'),
      ok: t('packs.remove'),
      tone: 'danger',
      run: () => packs.remove(id),
      afterRun: () => {
        void tick().then(() => {
          const target =
            document.querySelector<HTMLElement>(`[data-testid="pack-download-${id}"]`) ??
            document.querySelector<HTMLElement>(`[data-testid="pack-remove-${id}"]`);
          target?.focus();
        });
      },
    };
  }

  const enThesaurus = $derived(packs.pack('en-thesaurus'));
  const enGrammar = $derived(packs.pack('en-grammar'));
  const idThesaurus = $derived(packs.pack('id-thesaurus'));
  const idGrammar = $derived(packs.pack('id-grammar'));
  const localeFirstId = $derived(getLocale() === 'id');
  const enGrammarInstalled = $derived(enGrammar?.state === 'installed');
  const idGrammarInstalled = $derived(idGrammar?.state === 'installed');
  const anyGrammarInstalled = $derived(enGrammarInstalled || idGrammarInstalled);
  const activeId = $derived(editorSession.activeId);
  const scenePaused = $derived(packs.isScenePaused(activeId));
</script>

{#snippet packRow(id: PackId, name: string, info: PackInfo | null, fallbackMb: string)}
  <div class="pack-row" data-testid="pack-row-{id}" data-state={info?.state ?? 'not_installed'}>
    <div class="pack-info">
      <div class="pack-name">{name}</div>
      <div class="pack-meta" role={info?.state === 'failed' ? 'status' : undefined}>
        {stateLine(info, fallbackMb)}
      </div>
      {#if info?.state === 'downloading' && info.progress}
        {@const total = info.progress.total ?? info.download_bytes ?? 0}
        <div
          class="bar"
          role="progressbar"
          aria-label={name}
          aria-valuemin={0}
          aria-valuenow={info.progress.downloaded}
          aria-valuemax={total || 100}
        >
          <i style:width={total ? `${Math.min(100, (info.progress.downloaded / total) * 100)}%` : '30%'}></i>
        </div>
      {/if}
    </div>
    <div class="pack-actions">
      {#if info?.state === 'downloading'}
        <button type="button" class="link-btn" data-testid="pack-cancel-{id}" onclick={() => void packs.cancel(id)}>
          {t('packs.cancel')}
        </button>
      {:else if info?.state === 'installed'}
        <button type="button" class="link-btn remove-btn" data-testid="pack-remove-{id}" disabled={!!packs.busy[id]} onclick={() => confirmRemovePack(id, name)}>
          {t('packs.remove')}
        </button>
      {:else}
        <button type="button" class="quiet-btn" data-testid="pack-download-{id}" disabled={!!packs.busy[id]} onclick={() => void packs.download(id)}>
          {info?.state === 'failed' ? t('packs.tryAgain') : t('packs.download')}
        </button>
        {#if !mobile.active}
          <button type="button" class="link-btn" data-testid="pack-import-{id}" disabled={!!packs.busy[id]} onclick={() => void importFromFile(id)}>
            {t('packs.importFile')}
          </button>
        {/if}
      {/if}
    </div>
  </div>
{/snippet}

<section class="group" aria-labelledby="{uid}-title" data-testid="settings-language-packs">
  <h3 class="label-caps" id="{uid}-title">{t('packs.heading')}</h3>
  <p class="hint">{t('packs.intro')}</p>

  {#if localeFirstId}
    <h4 class="lang-head">{t('packs.langIndonesian')}</h4>
    {@render packRow('id-thesaurus', t('packs.idThesaurusName'), idThesaurus, sizeText(760_000))}
    {@render packRow('id-grammar', t('packs.idGrammarName'), idGrammar, sizeText(17_500))}

    <h4 class="lang-head">{t('packs.langEnglish')}</h4>
    {@render packRow('en-thesaurus', t('packs.thesaurusName'), enThesaurus, sizeText(4_080_000))}
    {@render packRow('en-grammar', t('packs.grammarName'), enGrammar, sizeText(3_250_000))}
  {:else}
    <h4 class="lang-head">{t('packs.langEnglish')}</h4>
    {@render packRow('en-thesaurus', t('packs.thesaurusName'), enThesaurus, sizeText(4_080_000))}
    {@render packRow('en-grammar', t('packs.grammarName'), enGrammar, sizeText(3_250_000))}

    <h4 class="lang-head">{t('packs.langIndonesian')}</h4>
    {@render packRow('id-thesaurus', t('packs.idThesaurusName'), idThesaurus, sizeText(760_000))}
    {@render packRow('id-grammar', t('packs.idGrammarName'), idGrammar, sizeText(17_500))}
  {/if}

  {#if anyGrammarInstalled}
    <div class="grammar-block">
      <label class="choice">
        <input
          type="checkbox"
          data-testid="settings-grammar-enabled"
          checked={settings.grammarEnabled}
          onchange={(e) => {
            settings.set('grammarEnabled', e.currentTarget.checked);
            if (e.currentTarget.checked && packs.workerError) packs.retryGrammarWorker();
            else packs.syncGrammar();
          }}
        />
        {t('packs.enableGrammar')}
      </label>

      {#if settings.grammarEnabled && packs.workerError}
        <p class="worker-err" role="status" data-testid="settings-grammar-error">
          <span>{t('packs.workerFailed')}</span>
          <button type="button" class="link-btn resume" onclick={() => packs.retryGrammarWorker()}>
            {t('packs.tryAgain')}
          </button>
        </p>
      {/if}

      <div class="opts" class:single={!enGrammarInstalled}>
        {#if enGrammarInstalled}
          <div class="opt">
            <span id="{uid}-dialect">{t('packs.dialectLabel')}</span>
            <Select
              testid="settings-grammar-dialect"
              labelledby="{uid}-dialect"
              value={settings.grammarDialect}
              options={dialectOptions}
              onchange={(value) => {
                settings.set('grammarDialect', value as GrammarDialect);
                packs.syncGrammar();
              }}
            />
          </div>
        {/if}
        <div class="opt">
          <span id="{uid}-preset">{t('packs.presetLabel')}</span>
          <Select
            testid="settings-grammar-preset"
            labelledby="{uid}-preset"
            value={settings.grammarPreset}
            options={presetOptions}
            onchange={(value) => {
              settings.set('grammarPreset', value as GrammarPreset);
              packs.syncGrammar();
            }}
          />
        </div>
      </div>
      <p class="hint">{t('packs.grammarQuietNote')}</p>
      {#if scenePaused && activeId}
        <button type="button" class="link-btn resume" data-testid="settings-grammar-resume" onclick={() => packs.togglePauseScene(activeId)}>
          {t('grammar.resumeScene')}
        </button>
      {/if}
    </div>
  {/if}

  {#if packs.customWords.length > 0}
    <details class="list" data-testid="settings-custom-words">
      <summary>
        <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
        {t('packs.customWordsSummary', { n: packs.customWords.length })}
      </summary>
      <div class="tags">
        {#each packs.customWords as word (word)}
          <span class="tag">
            {word}
            <button type="button" aria-label={t('packs.removeWord', { word })} onclick={() => void packs.removeWord(word)}>
              <Icon name="close" size={9} />
            </button>
          </span>
        {/each}
      </div>
    </details>
  {/if}

  {#if packs.ignoredRules.length > 0}
    <details class="list" data-testid="settings-ignored-rules">
      <summary>
        <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
        {t('packs.ignoredRulesSummary', { n: packs.ignoredRules.length })}
      </summary>
      <div class="tags">
        {#each packs.ignoredRules as rule (rule)}
          <span class="tag" title={rule}>
            {ruleLabel(rule)}
            <button type="button" aria-label={t('packs.restoreRule', { rule: ruleLabel(rule) })} onclick={() => void packs.restoreRule(rule)}>
              <Icon name="close" size={9} />
            </button>
          </span>
        {/each}
      </div>
    </details>
  {/if}
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 16px;
  }
  .group h3 {
    margin: 0 0 10px;
    font-weight: 400;
  }
  .hint {
    margin: 0 0 12px;
    font-size: var(--ui-small);
    color: var(--ink-3);
    line-height: 1.45;
    text-wrap: pretty;
  }
  .lang-head {
    margin: 20px 0 4px;
    font-size: var(--ui-small);
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
    color: var(--ink-2);
  }
  .hint + .lang-head {
    margin-top: 8px;
  }
  .pack-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 9px 0;
    border-top: 1px solid var(--line-soft);
  }
  .pack-info {
    min-width: 0;
    flex: 1;
  }
  .pack-name {
    font-size: 14px;
    color: var(--ink);
  }
  .pack-meta {
    margin-top: 2px;
    font-size: var(--ui-small);
    color: var(--ink-3);
  }
  .pack-row[data-state='failed'] .pack-meta {
    color: var(--shu);
  }
  :global(:root[data-theme='light']) .pack-row[data-state='failed'] .pack-meta {
    color: color-mix(in oklch, var(--shu) 86%, var(--ink));
  }
  .bar {
    margin-top: 5px;
    height: 2px;
    background: var(--line);
    border-radius: 1px;
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--akari);
  }
  .pack-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
    flex: none;
  }
  .quiet-btn {
    min-height: 28px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: var(--ui-small);
    color: var(--ink-2);
    transition: color 0.12s, border-color 0.12s;
  }
  @media (hover: hover) {
    .quiet-btn:hover:not(:disabled) {
      color: var(--ink);
      border-color: var(--ink-3);
    }
  }
  .link-btn {
    min-height: 28px;
    padding: 4px;
    font-size: var(--ui-small);
    color: var(--ink-2);
  }
  .remove-btn {
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 3px;
  }
  .pack-actions .link-btn:last-child {
    margin-right: -4px;
  }
  @media (hover: hover) {
    .link-btn:hover:not(:disabled) {
      color: var(--ink);
      text-decoration-color: var(--ink-3);
    }
  }
  .grammar-block {
    margin-top: 4px;
    padding-top: 12px;
    border-top: 1px solid var(--line-soft);
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 3px 0 6px;
    color: var(--ink);
    cursor: pointer;
    font-size: inherit;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--ink-2);
  }
  .opts {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    margin: 8px 0 12px;
  }
  .opts.single {
    grid-template-columns: 1fr;
  }
  .opt {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: var(--ui-small);
    color: var(--ink-2);
  }
  .resume {
    margin: -4px 0 8px -4px;
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 3px;
  }
  .worker-err {
    margin: 2px 0 8px;
    font-size: var(--ui-small);
    color: var(--shu);
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  :global(:root[data-theme='light']) .worker-err {
    color: color-mix(in oklch, var(--shu) 86%, var(--ink));
  }
  .worker-err .resume {
    margin: 0;
  }
  .list {
    margin: 10px 0 4px;
    font-size: var(--ui-small);
    color: var(--ink-2);
  }
  .list:last-child {
    margin-bottom: 6px;
  }
  .list summary {
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    color: var(--ink-2);
    list-style: none;
    padding: 2px 0;
  }
  .list summary::-webkit-details-marker {
    display: none;
  }
  .list .chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    transition: transform 0.2s;
  }
  .list[open] > summary .chev {
    transform: rotate(90deg);
  }
  @media (prefers-reduced-motion: reduce) {
    .list .chev {
      transition: none;
    }
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px;
    border: 1px solid var(--line);
    border-radius: 4px;
    line-height: 1.35;
    color: var(--ink-2);
  }
  .tag button {
    display: grid;
    place-items: center;
    padding: 2px;
    margin-right: -3px;
    color: var(--ink-3);
    border-radius: var(--radius-sm);
  }
  @media (hover: hover) {
    .tag button:hover {
      color: var(--shu);
    }
  }
  @media (pointer: coarse) {
    .quiet-btn,
    .link-btn,
    .tag button,
    .choice,
    .list summary,
    .opts :global([role='combobox']) {
      min-height: 44px;
    }
    .quiet-btn,
    .link-btn,
    .tag button {
      min-width: 44px;
    }
  }
</style>
