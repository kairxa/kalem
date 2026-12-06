<script lang="ts">
  import { intlTag, t, type MessageKey } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { isMobileOs } from '../../platform';
  import { settings, TYPE_RANGES, type FormattingMarks, type ParagraphStyle } from '../../stores/settings.svelte';
  import { deskRoom } from '../../stores/media.svelte';
  import FontPicker from './FontPicker.svelte';

  const uid = $props.id();

  const fits = $derived(deskRoom.column);
  const capped = $derived(fits !== null && fits < settings.editorWidth - 1 ? fits : null);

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

  function slide(key: SliderKey, input: HTMLInputElement) {
    settings.set(key, Math.round(Number(input.value) * 100) / 100);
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
      {#if s.key === 'editorWidth' && capped !== null}
        <p class="fits" data-testid="settings-column-fits" aria-live="polite">
          {t(settings.contentsOpen ? 'settings.columnFitsContents' : 'settings.columnFits', { width: t('settings.px', { n: capped }) })}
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

  <label class="choice file-names">
    <input type="checkbox" data-testid="settings-file-names-follow-titles" checked={settings.fileNamesFollowTitles}
      aria-describedby="{uid}-file-names" onchange={(e) => settings.set('fileNamesFollowTitles', e.currentTarget.checked)} />
    {t('settings.fileNamesFollowTitles')}
  </label>
  <p id="{uid}-file-names" class="hint">{t('settings.fileNamesFollowTitlesHint')}</p>

  <button type="button" class="reset" data-testid="settings-typography-reset" onclick={() => settings.resetTypography()}>
    {t('settings.resetTypography')}
  </button>
  <p class="hint">{t('settings.writingHint')}</p>
  <p class="hint">{t('settings.savedOnDevice')}</p>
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
  input[type='range'] {
    appearance: none;
    -webkit-appearance: none;
    display: block;
    width: 100%;
    height: 18px;
    margin: 0;
    background: transparent;
    cursor: pointer;
  }
  input[type='range']::-webkit-slider-runnable-track {
    height: 1px;
    background: var(--line);
  }
  input[type='range']::-moz-range-track {
    height: 1px;
    background: var(--line);
  }
  input[type='range']::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 11px;
    height: 11px;
    margin-top: -5px;
    border: 0;
    border-radius: 50%;
    background: var(--akari);
  }
  input[type='range']::-moz-range-thumb {
    width: 11px;
    height: 11px;
    border: 0;
    border-radius: 50%;
    background: var(--akari);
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
    accent-color: var(--akari);
    cursor: inherit;
  }
  .reset {
    margin: 0 0 12px;
    padding: 4px 0;
    font-size: 13px;
    color: var(--ink-2);
    text-decoration: underline;
    text-decoration-color: var(--line);
    text-underline-offset: 4px;
  }
  .reset:hover {
    color: var(--ink);
    text-decoration-color: var(--ink-3);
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
