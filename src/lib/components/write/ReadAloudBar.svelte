<script lang="ts">
  import { getLocale, t } from '../../i18n';
  import { project } from '../../stores/project.svelte';
  import { readAloud } from '../../stores/readAloud.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';

  let { tight = false }: { tight?: boolean } = $props();

  const SPEED_OPTIONS = [
    { value: '0.75', label: '0.75×' },
    { value: '1', label: '1.0×' },
    { value: '1.25', label: '1.25×' },
    { value: '1.5', label: '1.5×' },
    { value: '1.75', label: '1.75×' },
    { value: '2', label: '2.0×' },
  ];

  const voiceOptions = $derived(
    readAloud.voices.map((v) => ({
      value: v.uri,
      label: `${v.name} (${v.lang})`,
    })),
  );

  const bookLangLabel = $derived.by(() => {
    const code = (project.info?.lang ?? 'en').trim() || 'en';
    try {
      const uiLang = getLocale() || 'en';
      const display = new Intl.DisplayNames([uiLang], { type: 'language' }).of(code);
      if (display) return display;
    } catch {
    }
    return code.toUpperCase();
  });
</script>

{#if readAloud.availableOnPlatform && readAloud.visible}
  <div
    class="aloud-bar"
    class:tight
    role="region"
    aria-label={t('readAloud.action')}
    data-testid="read-aloud-bar"
  >
    <span class="sr-only" aria-live="polite">{readAloud.statusAnnouncement}</span>
    {#if readAloud.state === 'unavailable'}
      <p class="msg" data-testid="read-aloud-unavailable">{t('readAloud.unavailable')}</p>
      <button
        type="button"
        class="ctrl"
        aria-label={t('common.close')}
        data-testid="read-aloud-stop"
        onclick={() => readAloud.stop()}
      >
        <Icon name="close" size={14} />
      </button>
    {:else}
      <div class="row">
        <button
          type="button"
          class="ctrl"
          aria-label={t('readAloud.prev')}
          data-testid="read-aloud-prev"
          disabled={readAloud.chunkIndex <= 0}
          onclick={() => readAloud.prev()}
        >
          <Icon name="skipPrev" size={14} />
        </button>
        <button
          type="button"
          class="ctrl primary"
          aria-label={readAloud.state === 'playing' ? t('readAloud.pause') : t('readAloud.play')}
          data-testid="read-aloud-toggle"
          onclick={() => readAloud.togglePlayPause()}
        >
          <Icon name={readAloud.state === 'playing' ? 'pause' : 'play'} size={14} />
        </button>
        <button
          type="button"
          class="ctrl"
          aria-label={t('readAloud.next')}
          data-testid="read-aloud-next"
          disabled={readAloud.chunkIndex + 1 >= readAloud.totalChunks}
          onclick={() => readAloud.next()}
        >
          <Icon name="skipNext" size={14} />
        </button>

        <span class="counter" data-testid="read-aloud-progress">
          {readAloud.chunkIndex + 1} / {readAloud.totalChunks}
        </span>

        <div class="picker speed">
          <Select
            label={t('readAloud.speed')}
            value={String(readAloud.rate)}
            options={SPEED_OPTIONS}
            onchange={(v) => readAloud.setRate(Number(v))}
          />
        </div>

        {#if voiceOptions.length > 0 && readAloud.selectedVoiceUri}
          <div class="picker voice">
            <Select
              label={t('readAloud.voice')}
              value={readAloud.selectedVoiceUri}
              options={voiceOptions}
              onchange={(v) => readAloud.setVoice(v)}
            />
          </div>
        {/if}

        <button
          type="button"
          class="ctrl"
          aria-label={t('readAloud.stop')}
          data-testid="read-aloud-stop"
          onclick={() => readAloud.stop()}
        >
          <Icon name="close" size={14} />
        </button>
      </div>
      {#if !readAloud.hasLangVoice}
        <p class="lang-note" data-testid="read-aloud-lang-note">
          {t('readAloud.noLangVoice', { lang: bookLangLabel })}
        </p>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .aloud-bar {
    position: absolute;
    left: 50%;
    bottom: 16px;
    transform: translateX(-50%);
    z-index: 30;
    max-width: min(680px, calc(100% - 24px));
    background: var(--bg-drawer);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    padding: 8px 10px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .aloud-bar.tight {
    bottom: 58px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: nowrap;
  }
  .ctrl {
    flex: none;
    min-width: 32px;
    min-height: 32px;
    border-radius: var(--radius-btn);
    border: 1px solid var(--line);
    background: var(--bg-raise);
    color: var(--ink);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
  }
  .ctrl.primary {
    background: color-mix(in oklch, var(--akari) 14%, transparent);
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    color: var(--akari);
  }
  .ctrl.primary:hover:not(:disabled) {
    background: color-mix(in oklch, var(--akari) 22%, transparent);
    color: var(--ink);
  }
  .ctrl:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .counter {
    flex: none;
    font-size: 12px;
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
    padding: 0 4px;
    white-space: nowrap;
  }
  .picker.speed {
    flex: none;
    width: 78px;
  }
  .picker.voice {
    flex: 0 1 190px;
    min-width: 120px;
    max-width: 210px;
  }
  @media (max-width: 640px) {
    .row {
      flex-wrap: wrap;
    }
  }
  .msg,
  .lang-note {
    margin: 0;
    font-size: 12px;
    color: var(--ink-2);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
  }
</style>
