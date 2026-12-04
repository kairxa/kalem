<script module lang="ts">
  import type { BeatRow } from '../../plot/beats';

  let stashedStructureDraft: { session: number; source: string; rows: BeatRow[] } | null = null;
</script>

<script lang="ts">
  import { onMount, tick } from 'svelte';
  import beatsData from '../../../../src-tauri/resources/beats.v1.json';
  import { t } from '../../i18n';
  import { beatName, rowsToBeats, templateName, type RowsError } from '../../plot/beats';
  import { project } from '../../stores/project.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';
  import type { SelectOption } from '../ui/select';
  import { viewModal } from '../ui/sheet';

  interface Props {
    from: string;
    onclose: () => void;
  }
  let { from, onclose }: Props = $props();

  const uid = $props.id();
  type Row = BeatRow & { key: number };
  let next = 0;
  const row = (r: BeatRow): Row => ({ ...r, key: next++ });
  const num = (n: number | null | undefined) => (n === null || n === undefined ? '' : String(n));

  function templateRows(id: string): Row[] {
    const tpl = beatsData.templates.find((x) => x.id === id) ?? beatsData.templates[0];
    return tpl.beats.map((b) => {
      const end = 'end' in b ? (b.end as number) : null;
      return row({ id: b.id, name: beatName({ id: b.id, name: null, at: b.at, end }, tpl.id), at: num(b.at), end: num(end) });
    });
  }

  // svelte-ignore state_referenced_locally (prefilled once, when the sheet opens)
  const current = project.info?.plot.structure ?? null;
  // svelte-ignore state_referenced_locally
  const kept = project.info?.plot.custom_beats ?? [];
  const custom = current?.template === 'custom' ? current.beats : kept.length ? kept : null;
  const customRows = () => (custom ?? []).map((b) => row({ id: b.id, name: b.name ?? b.id, at: num(b.at), end: num(b.end) }));
  // svelte-ignore state_referenced_locally
  const start = beatsData.templates.some((x) => x.id === from) ? from : beatsData.templates[0].id;
  const restored = stashedStructureDraft?.session === project.session ? stashedStructureDraft : null;
  let source = $state(restored ? restored.source : custom ? 'custom' : start);
  let rows = $state<Row[]>(restored ? restored.rows.map((b) => row({ ...b })) : custom ? customRows() : templateRows(start));
  let problem = $state<RowsError | null>(null);
  let saving = $state(false);
  let edited = !!restored;
  let pending = $state<string | null>(null);

  function dismiss(discard = false) {
    if (discard || !edited) {
      stashedStructureDraft = null;
    } else {
      stashedStructureDraft = {
        session: project.session,
        source,
        rows: rows.map(({ id, name, at, end }) => ({ id, name, at, end })),
      };
    }
    onclose();
  }

  const sources: SelectOption[] = [
    ...(custom ? [{ value: 'custom', label: templateName('custom') }] : []),
    ...beatsData.templates.map((x) => ({ value: x.id, label: templateName(x.id) })),
  ];

  let sheet = $state<HTMLElement | null>(null);

  onMount(() => {
    const opener = document.activeElement as HTMLElement | null;
    sheet?.querySelector<HTMLInputElement>('[data-testid="structure-name"]')?.focus();
    return () => {
      const lost = !document.activeElement || document.activeElement === document.body;
      if (lost && opener?.isConnected) opener.focus();
    };
  });

  function choose(value: string) {
    if (edited) {
      pending = value;
      return;
    }
    fill(value);
  }

  function fill(value: string) {
    pending = null;
    source = value;
    problem = null;
    edited = false;
    rows = value === 'custom' ? customRows() : templateRows(value);
  }

  async function answer(replace: boolean) {
    if (replace && pending) fill(pending);
    pending = null;
    await tick();
    sheet?.querySelector<HTMLElement>('[data-testid="structure-from"]')?.focus();
  }

  async function add() {
    edited = true;
    const last = rows.at(-1);
    rows.push(row({ id: null, name: '', at: last?.at || '0', end: '' }));
    problem = null;
    await tick();
    const names = sheet?.querySelectorAll<HTMLInputElement>('[data-testid="structure-name"]');
    names?.[names.length - 1]?.focus();
  }

  async function remove(i: number) {
    edited = true;
    rows.splice(i, 1);
    problem = null;
    await tick();
    const names = sheet?.querySelectorAll<HTMLInputElement>('[data-testid="structure-name"]');
    (names?.[Math.min(i, names.length - 1)] ?? sheet?.querySelector<HTMLElement>('[data-testid="structure-add"]'))?.focus();
  }

  const FIELD: Record<RowsError['error'], string> = { errorEmpty: 'structure-add', errorName: 'structure-name', errorAt: 'structure-at', errorEnd: 'structure-end' };
  const MESSAGE = {
    errorEmpty: 'structure.errorEmpty',
    errorName: 'structure.errorName',
    errorAt: 'structure.errorAt',
    errorEnd: 'structure.errorEnd',
  } as const;
  const bad = (i: number, field: string) => !!problem && problem.row === i && FIELD[problem.error] === field;

  async function save() {
    if (saving) return;
    const result = rowsToBeats(rows);
    if ('error' in result) {
      problem = result;
      await tick();
      const target = result.row < 0 ? sheet?.querySelector<HTMLElement>(`[data-testid="${FIELD[result.error]}"]`) : sheet?.querySelectorAll<HTMLElement>(`[data-testid="${FIELD[result.error]}"]`)[result.row];
      target?.focus();
      return;
    }
    problem = null;
    saving = true;
    const ok = await project.setPlot((p) => ({ ...p, structure: { template: 'custom', beats: result.beats } }));
    saving = false;
    if (ok) {
      stashedStructureDraft = null;
      onclose();
    }
  }

  function tabbables(): HTMLElement[] {
    return sheet ? [...sheet.querySelectorAll<HTMLElement>('button:not(:disabled), input')] : [];
  }

  function onkeydown(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      if (pending) void answer(false);
      else dismiss(false);
    } else if (e.key === 'Enter' && (e.target as HTMLElement).tagName === 'INPUT') {
      e.preventDefault();
      void save();
    } else if (e.key === 'Tab') {
      const list = tabbables();
      if (!list.length) return;
      const first = list[0];
      const last = list[list.length - 1];
      const active = document.activeElement;
      if (e.shiftKey && (active === first || !sheet?.contains(active))) {
        e.preventDefault();
        last.focus();
      } else if (!e.shiftKey && (active === last || !sheet?.contains(active))) {
        e.preventDefault();
        first.focus();
      }
    }
  }
</script>

<div class="scrim" role="presentation" onclick={() => dismiss(false)}></div>
<div
  class="sheet"
  role="dialog"
  data-chrome="sheet"
  aria-modal="true"
  aria-labelledby="{uid}-title"
  tabindex="-1"
  data-testid="structure-sheet"
  bind:this={sheet}
  {@attach viewModal}
  {onkeydown}
>
  <h2 id="{uid}-title">{t('structure.title')}</h2>

  <div class="from">
    <span class="lab" id="{uid}-from">{t('structure.startFrom')}</span>
    <Select testid="structure-from" labelledby="{uid}-from" width="auto" value={source} options={sources} onchange={choose} />
  </div>
  {#if pending}
    <div class="replace" role="alert" data-testid="structure-replace">
      <p>{t('structure.replaceAsk', { name: templateName(pending) })}</p>
      <button class="btn-cancel" data-testid="structure-replace-cancel" onclick={() => void answer(false)}>{t('structure.replaceCancel')}</button>
      <button class="btn-action" data-testid="structure-replace-ok" onclick={() => void answer(true)}>{t('structure.replaceOk')}</button>
    </div>
  {/if}

  <div class="table" role="group" aria-label={t('structure.title')}>
    <div class="head" aria-hidden="true">
      <span>{t('structure.beatName')}</span>
      <span>{t('structure.at')}</span>
      <span>{t('structure.end')}</span>
      <span></span>
    </div>
    {#each rows as r, i (r.key)}
      <div class="row" data-testid="structure-row">
        <input
          class="name"
          data-testid="structure-name"
          aria-label={t('structure.beatName')}
          aria-invalid={bad(i, 'structure-name') || undefined}
          aria-describedby={bad(i, 'structure-name') ? `${uid}-err` : undefined}
          maxlength="80"
          bind:value={r.name}
          oninput={() => {
            problem = null;
            edited = true;
          }}
        />
        <input
          class="pct"
          data-testid="structure-at"
          inputmode="decimal"
          aria-label={t('structure.at')}
          aria-invalid={bad(i, 'structure-at') || undefined}
          aria-describedby={bad(i, 'structure-at') ? `${uid}-err` : undefined}
          bind:value={r.at}
          oninput={() => {
            problem = null;
            edited = true;
          }}
        />
        <input
          class="pct"
          data-testid="structure-end"
          inputmode="decimal"
          aria-label={t('structure.end')}
          aria-invalid={bad(i, 'structure-end') || undefined}
          aria-describedby={bad(i, 'structure-end') ? `${uid}-err` : undefined}
          bind:value={r.end}
          oninput={() => {
            problem = null;
            edited = true;
          }}
        />
        <button class="rm" data-testid="structure-remove" aria-label={t('structure.remove', { name: r.name.trim() || String(i + 1) })} onclick={() => void remove(i)}>
          <Icon name="close" size={12} />
        </button>
      </div>
    {/each}
  </div>

  <button class="add" data-testid="structure-add" onclick={() => void add()}>
    <Icon name="plus" size={12} />{t('structure.add')}
  </button>

  {#if problem}
    <p class="error" id="{uid}-err" role="alert" data-testid="structure-error">{t(MESSAGE[problem.error])}</p>
  {/if}

  <div class="sheet-actions">
    <button class="btn-cancel" data-testid="structure-cancel" onclick={() => dismiss(true)}>{t('structure.cancel')}</button>
    <button class="btn-action" data-testid="structure-save" disabled={saving} onclick={() => void save()}>{t('structure.save')}</button>
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.2s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(460px, 100vw);
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    border-top: 2px solid var(--akari);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 16px 22px 32px;
    z-index: 41;
    animation: slide 0.18s var(--ease);
  }
  h2 {
    margin: 0;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--line-soft);
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .from {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 14px 0 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .lab,
  .head {
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .table {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin-top: 10px;
  }
  .head,
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 62px 62px 26px;
    gap: 6px;
    align-items: center;
  }
  .head {
    padding-bottom: 4px;
    border-bottom: 1px solid var(--line-soft);
    margin-bottom: 4px;
  }
  input {
    min-width: 0;
    padding: 3px 6px;
    border: 1px solid transparent;
    border-radius: 4px;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: 14px;
    outline: none;
    transition: border-color 0.2s;
  }
  input.name {
    font-family: var(--serif);
    font-size: 15px;
  }
  input.pct {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  input:hover {
    border-color: var(--line-soft);
  }
  input:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    background: var(--bg);
  }
  input[aria-invalid='true'] {
    border-color: color-mix(in oklch, var(--shu) 60%, transparent);
  }
  .rm {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 4px;
    color: var(--ink-3);
  }
  .rm:hover {
    color: var(--ink);
    background: var(--bg-raise);
  }
  .rm:focus-visible,
  .add:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
    padding: 3px 10px;
    border: 1px solid var(--line);
    border-radius: 999px;
    font-size: 12px;
    color: var(--ink-2);
  }
  .add:hover {
    color: var(--ink);
    border-color: var(--ink-3);
  }
  .replace {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    align-items: center;
    margin: 0 0 14px;
    padding: 10px 12px;
    border: 1px solid var(--line-soft);
    border-radius: 6px;
    font-size: 13px;
    color: var(--ink-2);
  }
  .replace p {
    flex-basis: 100%;
    margin: 0;
  }
  .error {
    margin: 14px 0 0;
    font-size: 13px;
    color: var(--shu);
  }
  .sheet-actions {
    margin-top: 20px;
  }
  @keyframes slide {
    from {
      transform: translateX(16px);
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
    input {
      transition: none;
    }
  }
</style>
