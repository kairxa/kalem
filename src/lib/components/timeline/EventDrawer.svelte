<script lang="ts">
  import { onMount } from 'svelte';
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { PlotlineDef } from '../../ipc/types/PlotlineDef';
  import { timeline } from '../../stores/timeline.svelte';
  import { minutesOf } from '../../timeline/layout';
  import { reason } from '../../timeline/text';

  let { plotlines, onclose }: { plotlines: readonly PlotlineDef[]; onclose: () => void } = $props();
  const uid = $props.id();
  let title = $state('');
  let when = $state('');
  let end = $state('');
  let circa = $state(false);
  let memory = $state(false);
  let lines = $state<string[]>([]);
  let people = $state('');
  let place = $state('');
  let notes = $state('');
  let preview = $state<{ ok: boolean; text: string } | null>(null);
  let busy = $state(false);
  let root = $state<HTMLElement | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  onMount(() => {
    root?.querySelector<HTMLInputElement>('input')?.focus();
    return () => clearTimeout(timer);
  });

  function check() {
    clearTimeout(timer);
    if (!when.trim()) {
      preview = null;
      timeline.preview = null;
      return;
    }
    timer = setTimeout(async () => {
      try {
        const p = await ipc.timelineParse(when);
        preview = { ok: true, text: p.display_long };
        timeline.preview = minutesOf(p.start, timeline.snap?.hours_per_day ?? 24);
      } catch (e) {
        preview = { ok: false, text: t('timeline.ledger.unreadable', { reason: reason(e) }) };
        timeline.preview = null;
      }
    }, 200);
  }

  async function add() {
    if (!title.trim() || !when.trim() || busy) return;
    busy = true;
    const id = await timeline.createEvent({
      id: '',
      title: title.trim(),
      when: when.trim(),
      when_end: end.trim() || null,
      circa,
      plotlines: lines,
      participants: people
        .split(',')
        .map((p) => p.trim())
        .filter(Boolean),
      location: place.trim() || null,
      notes: notes.trim() || null,
      is_memory: memory,
    });
    busy = false;
    if (id) {
      timeline.preview = null;
      timeline.announce = t('timeline.added', { title: title.trim() });
      onclose();
    }
  }

  function keys(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      timeline.preview = null;
      onclose();
    } else if (e.key === 'Enter' && (e.target as HTMLElement).tagName === 'INPUT' && !e.isComposing) {
      e.preventDefault();
      void add();
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="sub-drawer" aria-labelledby="{uid}-h" data-testid="timeline-add-drawer" bind:this={root} onkeydown={keys}>
  <h2 class="sd-h" id="{uid}-h">{t('timeline.add.title')} <code>{t('timeline.code.file')}</code></h2>
  <div class="form">
    <div class="f wide">
      <label for="{uid}-t">{t('timeline.ledger.name')}</label>
      <input id="{uid}-t" type="text" data-testid="timeline-add-title" bind:value={title} />
    </div>
    <div class="f">
      <label for="{uid}-w">{t('timeline.ledger.when')}</label>
      <input id="{uid}-w" type="text" class="mono" data-testid="timeline-add-when" placeholder={t('timeline.add.whenHint')} bind:value={when} oninput={check} />
    </div>
    <div class="f">
      <label for="{uid}-e">{t('timeline.ledger.ends')}</label>
      <input id="{uid}-e" type="text" class="mono" bind:value={end} />
    </div>
    <div class="f">
      <label for="{uid}-p">{t('timeline.ledger.people')}</label>
      <input id="{uid}-p" type="text" bind:value={people} />
    </div>
    <div class="f">
      <label for="{uid}-l">{t('timeline.ledger.place')}</label>
      <input id="{uid}-l" type="text" bind:value={place} />
    </div>
    <div class="f wide">
      <label for="{uid}-n">{t('timeline.ledger.notes')}</label>
      <input id="{uid}-n" type="text" bind:value={notes} />
    </div>
    <div class="f wide row">
      <span class="lab" id="{uid}-pl">{t('timeline.ledger.plotlines')}</span>
      <div class="chips" role="group" aria-labelledby="{uid}-pl">
        {#each plotlines as p (p.id)}
          <button type="button" class="chip" aria-pressed={lines.includes(p.id)} onclick={() => (lines = lines.includes(p.id) ? lines.filter((x) => x !== p.id) : [...lines, p.id])}>{p.name ?? p.id}</button>
        {/each}
      </div>
      <label class="tick"><input type="checkbox" bind:checked={circa} />{t('timeline.ledger.circa')}</label>
      <label class="tick"><input type="checkbox" bind:checked={memory} />{t('timeline.add.memory')}</label>
    </div>
  </div>
  {#if preview}
    <p class="hint" class:bad={!preview.ok} role="status" data-testid="timeline-add-preview">{preview.text}</p>
  {/if}
  <div class="acts">
    <button type="button" class="btn-cancel" onclick={() => ((timeline.preview = null), onclose())}>{t('timeline.sheet.cancel')}</button>
    <button type="button" class="btn-action" data-testid="timeline-add-save" disabled={busy || !title.trim() || !when.trim()} onclick={() => void add()}>{t('timeline.add.save')}</button>
  </div>
</section>

<style>
  .sub-drawer {
    margin: 0 0 10px;
    padding: 10px 14px 12px;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 55%, var(--bg));
  }
  .sd-h {
    margin: 0 0 8px;
    font-weight: 400;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .sd-h code {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 11.5px;
    color: var(--ink-3);
    margin-left: 6px;
  }
  .form {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px 14px;
  }
  .f {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .f.wide {
    grid-column: span 2;
  }
  .f.row {
    grid-column: 1 / -1;
    flex-direction: row;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
  }
  @media (max-width: 760px) {
    .form {
      grid-template-columns: 1fr 1fr;
    }
  }
  label,
  .lab {
    font-size: 10.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  input[type='text'] {
    min-width: 0;
    min-height: 30px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    padding: 3px 1px;
    color: var(--ink);
    font-size: 13px;
  }
  input:focus {
    outline: none;
    border-bottom-color: var(--akari);
  }
  .mono {
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12.5px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 12px;
  }
  .chip {
    min-height: 28px;
    font-size: 13px;
    color: var(--ink-3);
    border-bottom: 1px solid transparent;
  }
  .chip[aria-pressed='true'] {
    color: var(--ink);
    border-bottom-color: var(--akari);
  }
  .tick {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 28px;
    text-transform: none;
    letter-spacing: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--ink-2);
  }
  .tick input {
    accent-color: var(--akari);
  }
  .hint {
    margin: 8px 0 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 13px;
    color: var(--ink-2);
  }
  .hint.bad {
    color: var(--shu);
  }
  .acts {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    margin-top: 10px;
  }
</style>
