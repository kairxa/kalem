<script lang="ts" module>
  const BUNDLED_WORDLIST_SOURCES = [
    { id: 'eff-long-wordlist', title: 'EFF Long Wordlist', licence: 'CC-BY-3.0', url: 'https://www.eff.org/dice' },
    {
      id: 'opus-opensubtitles-2024-id',
      title: 'OpenSubtitles 2024 Indonesian word frequency (OPUS / @zxcvbn-ts/language-id)',
      licence: 'ODC-BY-1.0',
      url: 'https://opus.nlpl.eu/ · https://www.opensubtitles.org/',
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
  import { cultureName } from '../names/names';
  import { update } from '../../update/update.svelte';
  import { ui } from '../../stores/ui.svelte';

  let { edition = null }: { edition?: Promise<string> | null } = $props();
  const status = $derived(update.status);
  let withAi = $state<string | null>(null);
  $effect(() => {
    if (edition) void edition.then(
      (s) => (withAi = s),
      (e: unknown) => ui.report(e),
    );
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
  <p class="hint pay" data-testid="about-pay">{t('about.pay')} <span class="url">{ITCH_URL}</span></p>
  <button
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
  <h4 id="{uid}-licence">{t('about.licenceTitle')}</h4>
  <p class="hint licence" data-testid="about-licence">{t('about.licence', { holder: COPYRIGHT_HOLDER })} <span class="url">{LICENCE_URL}</span></p>
  <p class="hint licence" data-testid="about-trademark">{t('about.trademark', { holder: COPYRIGHT_HOLDER })}</p>
  <h4 id="{uid}-src">{t('settings.sources')}</h4>
  <p class="hint">{t('settings.sourcesHint')}</p>

  <h5>{t('settings.sourcesNames')}</h5>
  {#if failed}
    <p class="hint">{t('settings.sourcesNone')}</p>
  {:else if sources}
    <ul aria-label={t('settings.sourcesNames')}>
      {#each sources as s (s.id)}
        <li data-testid="about-source" data-source-id={s.id}>
          <span class="title">{s.title}</span>
          <span class="meta">{t('settings.licence', { licence: s.licence })}{#if s.cultures.length}{` · ${s.cultures.map((c) => cultureName(c)).join(', ')}`}{/if}</span>
          <span class="url">{s.url}</span>
        </li>
      {/each}
    </ul>
  {/if}

  <h5>{t('settings.sourcesWordlists')}</h5>
  <ul aria-label={t('settings.sourcesWordlists')}>
    {#each BUNDLED_WORDLIST_SOURCES as w (w.id)}
      <li data-testid="about-wordlist" data-wordlist-id={w.id}>
        <span class="title">{w.title}</span>
        <span class="meta">{t('settings.licence', { licence: w.licence })}</span>
        <span class="url">{w.url}</span>
      </li>
    {/each}
  </ul>

  <h5>{t('settings.sourcesFonts')}</h5>
  <ul aria-label={t('settings.sourcesFonts')}>
    {#each BUNDLED_FONT_SOURCES as f (f.id)}
      <li data-testid="about-font" data-font-id={f.id}>
        <span class="title">{f.title}</span>
        <span class="meta">{t('settings.licence', { licence: f.licence })}</span>
        <span class="url">{f.url}</span>
      </li>
    {/each}
  </ul>

  <h5>{t('settings.sourcesPacks')}</h5>
  <ul aria-label={t('settings.sourcesPacks')}>
    {#each OPTIONAL_PACK_SOURCES as p (p.id)}
      <li data-testid="about-pack" data-pack-id={p.id}>
        <span class="title">{p.title}</span>
        <span class="meta">{t('settings.licence', { licence: p.licence })}</span>
        <span class="url">{p.url}</span>
      </li>
    {/each}
  </ul>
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
  .pay .url {
    user-select: text;
  }
  .hint.licence {
    margin-bottom: 16px;
  }
  .report {
    display: inline-block;
    margin: 4px 0 16px;
    padding: 3px 10px;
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
  h4 {
    margin: 0 0 4px;
    font-size: 13px;
    font-weight: 400;
    color: var(--ink-2);
  }
  h5 {
    margin: 14px 0 6px;
    font-size: 12px;
    font-weight: 400;
    color: var(--ink-3);
  }
  .hint {
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--ink-3);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  li {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .title {
    color: var(--ink);
    font-size: 14px;
  }
  .meta {
    font-size: 12px;
    color: var(--ink-3);
  }
  .url {
    font-size: 12px;
    color: var(--ink-2);
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
