<script lang="ts">
  import { tick } from 'svelte';
  import { intlTag, t, type MessageKey } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { isMobileOs } from '../../platform';
  import {
    settings,
    TYPE_RANGES,
    TYPOGRAPHY_DEFAULTS,
    type FormattingMarks,
    type ParagraphStyle,
    type Typography,
  } from '../../stores/settings.svelte';
  import { besideRoom, deskRoom } from '../../stores/media.svelte';
  import FontPicker from './FontPicker.svelte';

  const uid = $props.id();

  const fits = $derived(deskRoom.column);
  const capped = $derived(fits !== null && fits < settings.editorWidth - 1 ? fits : null);
  const atDefaults = $derived(
    settings.editorFont === TYPOGRAPHY_DEFAULTS.editorFont &&
      settings.editorSize === TYPOGRAPHY_DEFAULTS.editorSize &&
      settings.editorLeading === TYPOGRAPHY_DEFAULTS.editorLeading &&
      settings.editorWidth === TYPOGRAPHY_DEFAULTS.editorWidth &&
      settings.paragraphStyle === TYPOGRAPHY_DEFAULTS.paragraphStyle,
  );

  let undoPrev = $state<Typography | null>(null);
  let resetBtn = $state<HTMLButtonElement | null>(null);
  let undoBtn = $state<HTMLButtonElement | null>(null);

  $effect(() => {
    if (undoPrev && !atDefaults) {
      undoPrev = null;
    }
  });

  type SliderKey = keyof typeof TYPE_RANGES;
  const allSliders: { key: SliderKey; label: MessageKey; testid: string }[] = [
    { key: 'editorSize', label: 'settings.textSize', testid: 'settings-text-size' },
    { key: 'editorLeading', label: 'settings.lineSpacing', testid: 'settings-line-spacing' },
    { key: 'editorWidth', label: 'settings.columnWidth', testid: 'settings-column-width' },
  ];
  const sliders = $derived(
    isMobileOs() && mobile.isPhone
      ? allSliders.filter((s) => s.key !== 'editorWidth')
      : allSliders,
  );
  const styles: [ParagraphStyle, MessageKey][] = [
    ['spaced', 'settings.paragraphSpaced'],
    ['book', 'settings.paragraphBook'],
  ];
  const marks: [FormattingMarks, MessageKey][] = [
    ['never', 'settings.marksNever'],
    ['active-line', 'settings.marksActiveLine'],
  ];

  function shown(key: SliderKey, value: number): string {
    if (key !== 'editorLeading') return t('settings.px', { n: value });
    return new Intl.NumberFormat(intlTag(), { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(value);
  }

  function pctOf(key: SliderKey, value: number): string {
    const r = TYPE_RANGES[key];
    return `${Math.max(0, Math.min(100, ((value - r.min) / (r.max - r.min)) * 100))}%`;
  }

  function slide(key: SliderKey, input: HTMLInputElement) {
    settings.set(key, Math.round(Number(input.value) * 100) / 100);
  }

  async function resetTypography() {
    if (atDefaults) return;
    undoPrev = { ...settings.typography };
    settings.resetTypography();
    await tick();
    undoBtn?.focus();
  }

  async function undoTypography() {
    if (!undoPrev) return;
    const prev = undoPrev;
    undoPrev = null;
    settings.restoreTypography(prev);
    await tick();
    resetBtn?.focus();
  }
</script>

<section class="group" aria-labelledby="{uid}-writing" data-testid="settings-writing">
  <h3 class="label-caps" id="{uid}-writing">{t('settings.writing')}</h3>

  <FontPicker />

  {#each sliders as s (s.key)}
    {@const range = TYPE_RANGES[s.key]}
    {@const value = settings[s.key]}
    <div class="slider">
      <div class="row">
        <label for="{uid}-{s.key}">{t(s.label)}</label>
        <output for="{uid}-{s.key}" data-testid="{s.testid}-value">{shown(s.key, value)}</output>
      </div>
      <div class="range-wrap" style:--pct={pctOf(s.key, value)} style:--def={pctOf(s.key, TYPOGRAPHY_DEFAULTS[s.key])}>
        <span class="def-tick" aria-hidden="true"></span>
        <input
          id="{uid}-{s.key}"
          type="range"
          data-testid={s.testid}
          min={range.min}
          max={range.max}
          step={range.step}
          {value}
          aria-valuetext={shown(s.key, value)}
          oninput={(e) => slide(s.key, e.currentTarget)}
        />
      </div>
      {#if s.key === 'editorWidth' && capped !== null}
        <p class="fits" data-testid="settings-column-fits" aria-live="polite">
          {t(settings.contentsOpen && besideRoom.matches ? 'settings.columnFitsContents' : 'settings.columnFits', { width: t('settings.px', { n: capped }) })}
        </p>
      {/if}
    </div>
  {/each}

  <fieldset data-testid="settings-paragraph-style">
    <legend>{t('settings.paragraphStyle')}</legend>
    {#each styles as [value, key] (value)}
      <label class="choice">
        <input type="radio" name="{uid}-paragraphs" {value} checked={settings.paragraphStyle === value} onchange={() => settings.set('paragraphStyle', value)} />
        {t(key)}
      </label>
    {/each}
  </fieldset>

  <div class="reset-row">
    <button
      type="button"
      class="reset"
      class:muted={atDefaults}
      aria-disabled={atDefaults}
      data-testid="settings-typography-reset"
      bind:this={resetBtn}
      onclick={() => void resetTypography()}
    >
      {t('settings.resetTypography')}
    </button>
    {#if undoPrev}
      <button
        type="button"
        class="undo"
        data-testid="settings-typography-undo"
        bind:this={undoBtn}
        onclick={() => void undoTypography()}
      >
        {t('settings.undo')}
      </button>
    {/if}
  </div>

  <div class="sub-group">
    <h4 class="sub-head">{t('settings.typingAndFiles')}</h4>
    <fieldset data-testid="settings-formatting-marks">
      <legend>{t('settings.formattingMarks')}</legend>
      {#each marks as [value, key] (value)}
        <label class="choice">
          <input type="radio" name="{uid}-marks" {value} checked={settings.formattingMarks === value} onchange={() => settings.set('formattingMarks', value)} />
          {t(key)}
        </label>
      {/each}
    </fieldset>

    <label class="choice check">
      <input type="checkbox" data-testid="settings-smart-dashes" checked={settings.smartDashes} onchange={(e) => settings.set('smartDashes', e.currentTarget.checked)} />
      {t('settings.smartDashes')}
    </label>
    <label class="choice check">
      <input type="checkbox" data-testid="settings-smart-quotes" checked={settings.smartQuotes} onchange={(e) => settings.set('smartQuotes', e.currentTarget.checked)} />
      {t('settings.smartQuotes')}
    </label>
    <label class="choice check">
      <input
        type="checkbox"
        data-testid="settings-typewriter-scroll"
        checked={settings.typewriterScroll}
        aria-describedby="{uid}-typewriter"
        onchange={(e) => settings.set('typewriterScroll', e.currentTarget.checked)}
      />
      {t('settings.typewriterScroll')}
    </label>
    <p id="{uid}-typewriter" class="hint">{t('settings.typewriterScrollHint')}</p>

    <label class="choice file-names">
      <input
        type="checkbox"
        data-testid="settings-file-names-follow-titles"
        checked={settings.fileNamesFollowTitles}
        aria-describedby="{uid}-file-names"
        onchange={(e) => settings.set('fileNamesFollowTitles', e.currentTarget.checked)}
      />
      {t('settings.fileNamesFollowTitles')}
    </label>
    <p id="{uid}-file-names" class="hint">{t('settings.fileNamesFollowTitlesHint')}</p>
    <p class="hint">{t('settings.writingHint')}</p>
  </div>
</section>

<style>
  .group {
    border-top: 1px solid var(--line-soft);
    padding: 18px 0 6px;
  }
  .group h3 {
    margin: 0 0 14px;
    font-weight: 400;
  }
  .sub-group {
    margin-top: 14px;
    padding-top: 16px;
    border-top: 1px solid var(--line-soft);
  }
  .sub-head {
    margin: 0 0 12px;
    font-size: 12px;
    font-weight: 500;
    color: var(--ink-2);
  }
  .slider {
    margin: 0 0 14px;
  }
  .row {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    margin-bottom: 4px;
  }
  .row label {
    font-size: 13px;
    color: var(--ink-2);
  }
  output {
    font-size: var(--ui-small);
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
  }
  .range-wrap {
    position: relative;
    display: flex;
    align-items: center;
  }
  .def-tick {
    position: absolute;
    left: var(--def);
    top: 50%;
    width: 1px;
    height: 8px;
    transform: translate(-0.5px, -50%);
    background: var(--ink-3);
    opacity: 0.45;
    pointer-events: none;
  }
  input[type='range'] {
    position: relative;
    appearance: none;
    -webkit-appearance: none;
    display: block;
    width: 100%;
    height: 26px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 2px;
    border-radius: 1px;
    background: linear-gradient(to right, var(--akari) 0%, var(--akari) var(--pct), var(--line) var(--pct), var(--line) 100%);
  }
  input[type='range']::-moz-range-track {
    height: 2px;
    border-radius: 1px;
    background: linear-gradient(to right, var(--akari) 0%, var(--akari) var(--pct), var(--line) var(--pct), var(--line) 100%);
  }
  input[type='range']::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -6px;
    border: 0;
    border-radius: 50%;
    background: var(--akari);
    box-shadow: 0 0 0 2px var(--bg-drawer);
  }
  input[type='range']::-moz-range-thumb {
    width: 14px;
    height: 14px;
    border: 0;
    border-radius: 50%;
    background: var(--akari);
    box-shadow: 0 0 0 2px var(--bg-drawer);
  }
  input[type='range']:focus-visible::-webkit-slider-thumb {
    box-shadow: 0 0 0 2px var(--bg-drawer), 0 0 0 4px var(--focus-ring);
  }
  input[type='range']:focus-visible::-moz-range-thumb {
    box-shadow: 0 0 0 2px var(--bg-drawer), 0 0 0 4px var(--focus-ring);
  }
  @media (pointer: coarse) {
    input[type='range'] {
      height: 44px;
    }
    input[type='range']::-webkit-slider-thumb {
      width: 20px;
      height: 20px;
      margin-top: -9px;
    }
    input[type='range']::-moz-range-thumb {
      width: 20px;
      height: 20px;
    }
  }
  fieldset {
    border: 0;
    margin: 4px 0 14px;
    padding: 0;
    min-width: 0;
  }
  legend {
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
    margin: 4px 0 14px;
  }
  .file-names input {
    flex: none;
  }
  .choice input {
    margin: 0;
    width: 14px;
    height: 14px;
    accent-color: var(--ink-2);
    cursor: inherit;
  }
  .reset-row {
    display: flex;
    align-items: center;
    gap: 12px;
    margin: 0 0 4px;
  }
  .reset {
    padding: 4px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .reset:hover:not(.muted) {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
  }
  .reset.muted {
    color: var(--ink-3);
    text-decoration-color: transparent;
    cursor: default;
  }
  .undo {
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    background: var(--bg);
    font-size: 12px;
    color: var(--ink-2);
  }
  .undo:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .fits {
    margin: 6px 0 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .hint {
    margin: 0 0 14px;
    font-size: 12px;
    color: var(--ink-3);
  }
</style>
