<script lang="ts" module>
  const BUNDLED_WORDLIST_SOURCES = [
    { id: 'eff-long-wordlist', title: 'EFF Long Wordlist', licence: 'CC-BY-3.0', urls: ['https://www.eff.org/dice'] },
    {
      id: 'opus-opensubtitles-2024-id',
      title: 'OpenSubtitles 2024 Indonesian word frequency (OPUS / @zxcvbn-ts/language-id)',
      licence: 'ODC-BY-1.0',
      urls: ['https://opus.nlpl.eu/', 'https://www.opensubtitles.org/'],
    },
  ] as const;

  const BUNDLED_FONT_SOURCES = [
    { id: 'literata', title: 'Literata', licence: 'OFL-1.1', url: 'https://github.com/googlefonts/literata' },
    { id: 'ibm-plex-sans', title: 'IBM Plex Sans', licence: 'OFL-1.1', url: 'https://github.com/IBM/plex' },
    { id: 'ibm-plex-mono', title: 'IBM Plex Mono', licence: 'OFL-1.1', url: 'https://github.com/IBM/plex' },
    { id: 'atkinson-hyperlegible', title: 'Atkinson Hyperlegible', licence: 'OFL-1.1', url: 'https://www.brailleinstitute.org/freefont' },
    { id: 'libertinus-serif', title: 'Libertinus Serif', licence: 'OFL-1.1', url: 'https://github.com/alerque/libertinus' },
  ] as const;

  const OPTIONAL_PACK_SOURCES = [
    { id: 'oewn-2025', title: 'Open English WordNet 2025', licence: 'CC-BY-4.0', url: 'https://en-word.net' },
    { id: 'princeton-wordnet', title: 'Princeton WordNet 3.1', licence: 'WordNet License', url: 'https://wordnet.princeton.edu' },
    { id: 'wordnet-bahasa', title: 'Wordnet Bahasa (OMW Indonesian 2.0)', licence: 'MIT', url: 'https://github.com/wn-msa/wn-msa' },
    { id: 'harper', title: 'Harper', licence: 'Apache-2.0', url: 'https://writewithharper.com' },
  ] as const;

  const ITCH_URL = 'https://kairxa.itch.io/kalem';
  const COPYRIGHT_HOLDER = 'Putra Tanzil';
  const LICENCE_URL = 'https://www.gnu.org/licenses/gpl-3.0.html';
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc, type NameSource } from '../../ipc';
  import { isMobileOs } from '../../platform';
  import { cultureName } from '../names/names';
  import { update } from '../../update/update.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';

  let { edition = null }: { edition?: Promise<string> | null } = $props();
  const status = $derived(update.status);
  let withAi = $state<string | null>(null);
  $effect(() => {
    if (edition) {
      void edition.then(
        (s) => (withAi = s),
        (e: unknown) => ui.report(e),
      );
    }
  });

  const uid = $props.id();
  let sources = $state.raw<NameSource[] | null>(null);
  let failed = $state(false);

  onMount(() => {
    ipc.namesInfo().then(
      (info) => (sources = info.sources),
      (e) => {
        console.warn('[kalem] names_info', e);
        failed = true;
      },
    );
  });

  async function copyUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      ui.toast(t('settings.urlCopied', { url }), 'info', { key: 'about-url-copy' });
    } catch (e) {
      ui.report(e);
    }
  }
</script>

<section class="group" aria-labelledby="{uid}-about" data-testid="settings-about">
  <h3 class="label-caps" id="{uid}-about">{t('settings.about')}</h3>
  {#if status}
    <p class="version" data-testid="about-version">
      {t('about.version', { version: status.version })}
      {#if status.channel === 'alpha'}<span class="pill" data-testid="about-alpha">{t('alpha.pill')}</span>{/if}
    </p>
    <p class="edition" data-testid="about-edition" data-flavour={status.flavour}>
      {t(status.channel === 'alpha' ? 'about.channelAlpha' : 'about.channelStable')}{#if status.flavour === 'ai' && withAi}{' · '}{withAi}{/if}
    </p>
    {#if status.channel === 'alpha'}<p class="hint backup">{t('about.backup')}</p>{/if}
  {/if}
  {#if !isMobileOs()}
    <p class="hint pay" data-testid="about-pay">
      {t('about.pay')}
      <button
        type="button"
        class="url-copy"
        title={t('settings.copyUrl', { url: ITCH_URL })}
        aria-label={t('settings.copyUrl', { url: ITCH_URL })}
        data-testid="about-pay-copy"
        onclick={() => void copyUrl(ITCH_URL)}
      >
        {ITCH_URL}
      </button>
    </p>
  {/if}
  <button
    type="button"
    class="report"
    data-testid="about-report"
    aria-haspopup="dialog"
    onclick={() => {
      ui.settingsOpen = false;
      ui.openReport(null, () => {
        ui.openSettings?.('about');
        requestAnimationFrame(() => {
          const btn = document.querySelector<HTMLElement>('[data-testid="about-report"]');
          if (btn?.isConnected) btn.focus();
          else (document.querySelector<HTMLElement>('[data-testid="settings-open"]') ?? document.querySelector<HTMLElement>('[data-testid="contents-toggle"]'))?.focus();
        });
      });
    }}>{t('report.open')}</button
  >

  <div class="sub-block">
    <h4 id="{uid}-licence">{t('about.licenceTitle')}</h4>
    <p class="hint licence" data-testid="about-licence">
      {t('about.licence', { holder: COPYRIGHT_HOLDER })}
      <button
        type="button"
        class="url-copy"
        title={t('settings.copyUrl', { url: LICENCE_URL })}
        aria-label={t('settings.copyUrl', { url: LICENCE_URL })}
        data-testid="about-licence-copy"
        onclick={() => void copyUrl(LICENCE_URL)}
      >
        {LICENCE_URL}
      </button>
    </p>
    <p class="hint licence" data-testid="about-trademark">{t('about.trademark', { holder: COPYRIGHT_HOLDER })}</p>
  </div>

  <div class="sub-block">
    <h4 id="{uid}-src">{t('settings.sources')}</h4>
    <p class="hint">{t('settings.sourcesHint')}</p>

    <details class="src-group" data-testid="about-sources-names">
      <summary>
        <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
        <span class="sum-lbl">{t('settings.sourcesNames')}</span>
        {#if sources}<span class="cnt">{sources.length}</span>{/if}
      </summary>
      {#if failed}
        <p class="hint">{t('settings.sourcesNone')}</p>
      {:else if sources}
        <ul aria-label={t('settings.sourcesNames')}>
          {#each sources as s (s.id)}
            <li data-testid="about-source" data-source-id={s.id}>
              <span class="title">{s.title}</span>
              <span class="meta">{t('settings.licence', { licence: s.licence })}{#if s.cultures.length}{` · ${s.cultures.map((c) => cultureName(c)).join(', ')}`}{/if}</span>
              <button type="button" class="url-copy" title={t('settings.copyUrl', { url: s.url })} aria-label={t('settings.copyUrl', { url: s.url })} onclick={() => void copyUrl(s.url)}>{s.url}</button>
            </li>
          {/each}
        </ul>
      {/if}
    </details>

    <details class="src-group" data-testid="about-sources-wordlists">
      <summary>
        <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
        <span class="sum-lbl">{t('settings.sourcesWordlists')}</span>
        <span class="cnt">{BUNDLED_WORDLIST_SOURCES.length}</span>
      </summary>
      <ul aria-label={t('settings.sourcesWordlists')}>
        {#each BUNDLED_WORDLIST_SOURCES as w (w.id)}
          <li data-testid="about-wordlist" data-wordlist-id={w.id}>
            <span class="title">{w.title}</span>
            <span class="meta">{t('settings.licence', { licence: w.licence })}</span>
            <div class="url-list">
              {#each w.urls as u (u)}
                <button type="button" class="url-copy" title={t('settings.copyUrl', { url: u })} aria-label={t('settings.copyUrl', { url: u })} onclick={() => void copyUrl(u)}>{u}</button>
              {/each}
            </div>
          </li>
        {/each}
      </ul>
    </details>

    <details class="src-group" data-testid="about-sources-fonts">
      <summary>
        <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
        <span class="sum-lbl">{t('settings.sourcesFonts')}</span>
        <span class="cnt">{BUNDLED_FONT_SOURCES.length}</span>
      </summary>
      <ul aria-label={t('settings.sourcesFonts')}>
        {#each BUNDLED_FONT_SOURCES as f (f.id)}
          <li data-testid="about-font" data-font-id={f.id}>
            <span class="title">{f.title}</span>
            <span class="meta">{t('settings.licence', { licence: f.licence })}</span>
            <button type="button" class="url-copy" title={t('settings.copyUrl', { url: f.url })} aria-label={t('settings.copyUrl', { url: f.url })} onclick={() => void copyUrl(f.url)}>{f.url}</button>
          </li>
        {/each}
      </ul>
    </details>

    <details class="src-group" data-testid="about-sources-packs">
      <summary>
        <span class="chev" aria-hidden="true"><Icon name="chev" size={10} /></span>
        <span class="sum-lbl">{t('settings.sourcesPacks')}</span>
        <span class="cnt">{OPTIONAL_PACK_SOURCES.length}</span>
      </summary>
      <ul aria-label={t('settings.sourcesPacks')}>
        {#each OPTIONAL_PACK_SOURCES as p (p.id)}
          <li data-testid="about-pack" data-pack-id={p.id}>
            <span class="title">{p.title}</span>
            <span class="meta">{t('settings.licence', { licence: p.licence })}</span>
            <button type="button" class="url-copy" title={t('settings.copyUrl', { url: p.url })} aria-label={t('settings.copyUrl', { url: p.url })} onclick={() => void copyUrl(p.url)}>{p.url}</button>
          </li>
        {/each}
      </ul>
    </details>
  </div>
</section>

<style>
  .version {
    margin: 0 0 2px;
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
  .edition {
    margin: 0 0 4px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .backup {
    margin-bottom: 12px;
  }
  .pay {
    margin-bottom: 10px;
  }
  .hint.licence {
    margin-bottom: 12px;
  }
  .report {
    display: inline-block;
    margin: 4px 0 14px;
    padding: 4px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .report:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h3 {
    margin: 0 0 14px;
    font-weight: 400;
  }
  .sub-block {
    margin-top: 12px;
    padding-top: 14px;
    border-top: 1px solid var(--line-soft);
  }
  h4 {
    margin: 0 0 6px;
    font-size: 13px;
    font-weight: 500;
    color: var(--ink);
  }
  .hint {
    margin: 0 0 8px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-3);
  }
  .src-group {
    border-top: 1px solid var(--line-soft);
    padding: 6px 0;
  }
  .src-group summary {
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    cursor: pointer;
    list-style: none;
    font-size: 13px;
    color: var(--ink-2);
  }
  .src-group summary::-webkit-details-marker {
    display: none;
  }
  .src-group summary:hover {
    color: var(--ink);
  }
  .src-group .chev {
    display: grid;
    place-items: center;
    width: 12px;
    height: 12px;
    color: var(--ink-3);
    transition: transform 0.16s var(--ease);
  }
  .src-group[open] > summary .chev {
    transform: rotate(90deg);
  }
  .sum-lbl {
    flex: 1;
    min-width: 0;
  }
  .cnt {
    font-size: 12px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  ul {
    margin: 8px 0 6px 18px;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
  }
  .title {
    color: var(--ink);
    font-size: 13px;
  }
  .meta {
    font-size: 12px;
    color: var(--ink-3);
  }
  .url-list {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .url-copy {
    display: inline-flex;
    align-items: center;
    padding: 2px 6px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-sm);
    background: var(--bg);
    font-size: 12px;
    color: var(--ink-2);
    text-align: left;
    overflow-wrap: anywhere;
  }
  .url-copy:hover {
    border-color: var(--line);
    background: var(--bg-raise);
    color: var(--ink);
  }
  @media (prefers-reduced-motion: reduce) {
    .src-group .chev {
      transition: none;
    }
  }
</style>
