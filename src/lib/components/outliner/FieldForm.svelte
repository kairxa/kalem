<script module lang="ts">
  import type { FieldType } from '../../ipc';

  let stashedFieldDraft: { session: number; name: string; type: FieldType; options: string } | null = null;
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { KalemError, type FieldDef } from '../../ipc';
  import { fieldKey, fieldName, NEW_FIELD_TYPES, typeName, uniqueList } from '../../stores/fields';
  import { project } from '../../stores/project.svelte';
  import Select from '../ui/Select.svelte';

  let { onsaved, oncancel }: { onsaved: (def: FieldDef) => void; oncancel: () => void } = $props();

  const uid = $props.id();
  let form: HTMLFormElement;
  const restored = stashedFieldDraft?.session === project.session ? stashedFieldDraft : null;
  let name = $state(restored?.name ?? '');
  let type = $state<FieldType>(restored?.type ?? 'text');
  let options = $state(restored?.options ?? '');
  let error = $state<string | null>(null);
  let busy = $state(false);

  function dismiss(discard = false) {
    if (discard || (!name.trim() && !options.trim())) {
      stashedFieldDraft = null;
    } else {
      stashedFieldDraft = { session: project.session, name, type, options };
    }
    oncancel();
  }

  function clampHorizontal() {
    if (!form) return;
    form.style.left = '';
    if (getComputedStyle(form).position !== 'absolute') return;
    const r = form.getBoundingClientRect();
    const room = form.closest<HTMLElement>('.outliner')?.getBoundingClientRect();
    const minLeft = (room?.left ?? 0) + 8;
    const maxRight = (room?.right ?? window.innerWidth) - 8;
    if (r.right > maxRight) {
      const shift = Math.max(minLeft - r.left, maxRight - r.right);
      form.style.left = `${Math.round(shift)}px`;
    }
  }

  onMount(() => {
    clampHorizontal();
    form.querySelector<HTMLInputElement>('input')?.focus();
    const outside = (e: PointerEvent) => {
      const target = e.target as Element;
      if (
        !form.contains(target) &&
        !target.closest?.('[data-testid="outliner-columns"]') &&
        !target.closest?.('[role="listbox"]')
      ) {
        dismiss(false);
      }
    };
    window.addEventListener('pointerdown', outside, true);
    window.addEventListener('resize', clampHorizontal);
    return () => {
      window.removeEventListener('pointerdown', outside, true);
      window.removeEventListener('resize', clampHorizontal);
    };
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    const fields = project.info?.fields ?? [];
    const clean = name.trim();
    if (!clean) return (error = t('fieldForm.nameRequired'));
    const same = (a: string) => a.toLocaleLowerCase() === clean.toLocaleLowerCase();
    if (fields.some((f) => same(fieldName(f)) || same(f.key))) return (error = t('fieldForm.nameTaken', { name: clean }));
    const opts = type === 'choice' ? uniqueList(options.split(',')) : [];
    if (type === 'choice' && !opts.length) return (error = t('fieldForm.optionsRequired'));
    const def: FieldDef = { key: fieldKey(clean, fields.map((f) => f.key)), name: clean, type, options: opts, reserved: false };
    busy = true;
    try {
      const ok = await project.setFields([...fields, def]);
      if (!ok) return;
      stashedFieldDraft = null;
      onsaved(def);
    } catch (err) {
      const message = err instanceof KalemError ? err.message.replace(/^[a-z_]+: /, '') : String(err);
      error = t('fieldForm.failed', { message });
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      dismiss(false);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Esc cancels the form) -->
<form class="form" data-testid="field-form" aria-labelledby="{uid}-h" bind:this={form} onsubmit={save} {onkeydown}>
  <h3 id="{uid}-h">{t('fieldForm.title')}</h3>
  <label for="{uid}-name">{t('fieldForm.name')}</label>
  <input
    id="{uid}-name"
    data-testid="field-form-name"
    bind:value={name}
    autocomplete="off"
    aria-invalid={!!error || undefined}
    aria-describedby={error ? `${uid}-err` : undefined}
    oninput={() => (error = null)}
  />
  <label for="{uid}-type" id="{uid}-type-l">{t('fieldForm.type')}</label>
  <Select
    id="{uid}-type"
    class="type"
    testid="field-form-type"
    labelledby="{uid}-type-l"
    value={type}
    options={NEW_FIELD_TYPES.map((ft) => ({ value: ft, label: typeName(ft) }))}
    onchange={(v) => (type = v as FieldType)}
  />
  {#if type === 'choice'}
    <label for="{uid}-opts">{t('fieldForm.options')}</label>
    <input id="{uid}-opts" data-testid="field-form-options" bind:value={options} placeholder={t('fieldForm.optionsHint')} oninput={() => (error = null)} />
  {/if}
  {#if error}
    <p class="error" id="{uid}-err" data-testid="field-form-error" aria-live="polite">{error}</p>
  {/if}
  <div class="sheet-actions">
    <button type="button" class="btn-cancel" data-testid="field-form-cancel" onclick={() => dismiss(true)}>{t('smart.cancel')}</button>
    <button type="submit" class="btn-action" data-testid="field-form-save" disabled={busy || !name.trim()}>{t('fieldForm.save')}</button>
  </div>
</form>

<style>
  .form {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 21;
    width: 280px;
    padding: 14px 16px 12px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 14px 30px -18px var(--shadow);
    display: flex;
    flex-direction: column;
    text-transform: none;
    letter-spacing: normal;
  }
  h3 {
    margin: 0 0 10px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 17px;
    color: var(--ink);
  }
  label {
    margin: 12px 0 5px;
    font-size: 13px;
    color: var(--ink-2);
  }
  h3 + label {
    margin-top: 2px;
  }
  input,
  .form :global(.type) {
    min-height: 32px;
    padding: 5px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    color: var(--ink);
    font: inherit;
    font-size: 14px;
  }
  input:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 0;
  }
  input::placeholder {
    color: var(--ink-3);
  }
  input[aria-invalid='true'] {
    border-color: var(--shu);
  }
  input[aria-invalid='true']:focus-visible {
    border-color: var(--shu);
    outline-color: var(--shu);
  }
  .error {
    margin: 8px 0 0;
    font-size: 12px;
    color: var(--shu);
  }
  .sheet-actions {
    margin-top: 14px;
  }
</style>
