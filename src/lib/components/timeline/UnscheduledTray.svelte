<script lang="ts">
  import { t } from '../../i18n';
  import { ipc } from '../../ipc';
  import type { TimelineSnapshot } from '../../ipc/types/TimelineSnapshot';
  import { timeline } from '../../stores/timeline.svelte';
  import { reason } from '../../timeline/text';
  import { minutesOf, roman, segmentAt, type Layout } from '../../timeline/layout';

  let { snap, layout, onclose }: { snap: TimelineSnapshot; layout: Layout; onclose: () => void } = $props();
  const uid = $props.id();
  let drafts = $state<Record<string, string>>({});
  let notes = $state<Record<string, { ok: boolean; text: string }>>({});
  let timer: ReturnType<typeof setTimeout> | undefined;

  function check(id: string) {
    clearTimeout(timer);
    const text = drafts[id]?.trim();
    if (!text) {
      delete notes[id];
      timeline.preview = null;
      return;
    }
    timer = setTimeout(async () => {
      try {
        const p = await ipc.timelineParse(text);
        const minutes = minutesOf(p.start, snap.hours_per_day);
        const seg = segmentAt(layout, minutes);
        const where = seg?.kind === 'fold' && !seg.unfolded ? t('timeline.tray.splits', { years: seg.years }) : t('timeline.tray.lands');
        notes[id] = { ok: true, text: `${p.display_long} · ${where}` };
        timeline.preview = minutes;
      } catch (e) {
        notes[id] = { ok: false, text: t('timeline.ledger.unreadable', { reason: reason(e) }) };
        timeline.preview = null;
      }
    }, 200);
  }

  async function place(id: string, title: string) {
    const text = drafts[id]?.trim();
    if (!text) return;
    const ok = await timeline.setScene(id, { when: text }, t('timeline.undo.schedule'));
    if (ok) {
      timeline.preview = null;
      delete drafts[id];
      delete notes[id];
      timeline.selected = id;
      timeline.announce = t('timeline.tray.placed', { title });
    }
  }
</script>

<section class="tray" aria-labelledby="{uid}-h" data-testid="timeline-tray">
  <div class="tray-head">
    <h2 id="{uid}-h">{t('timeline.tray.title', { n: snap.unscheduled.length })}</h2>
    <button type="button" class="done" onclick={() => ((timeline.preview = null), onclose())}>{t('timeline.done')}</button>
  </div>
  {#if !snap.unscheduled.length}
    <p class="empty">{t('timeline.tray.empty')}</p>
  {/if}
  <ul>
    {#each snap.unscheduled as u (u.id)}
      <li data-testid="timeline-unscheduled" data-id={u.id}>
        <div class="who">
          <span class="ttl">{u.title}</span>
          {#if u.manuscript}<span class="cue">{t('timeline.cue', { chapter: roman(u.manuscript.chapter), scene: u.manuscript.scene })}</span>{/if}
          {#if u.synopsis}<span class="syn">{u.synopsis}</span>{/if}
        </div>
        <div class="set">
          <label class="vh" for="{uid}-{u.id}">{t('timeline.tray.when', { title: u.title })}</label>
          <input id="{uid}-{u.id}" type="text" placeholder={t('timeline.add.whenHint')} data-testid="timeline-unscheduled-when" bind:value={drafts[u.id]} oninput={() => check(u.id)} onkeydown={(e) => e.key === 'Enter' && !e.isComposing && void place(u.id, u.title)} />
          <button type="button" class="place" data-testid="timeline-unscheduled-place" disabled={!drafts[u.id]?.trim() || notes[u.id]?.ok === false} onclick={() => void place(u.id, u.title)}>{t('timeline.tray.place')}</button>
        </div>
        {#if notes[u.id]}<p class="note" class:bad={!notes[u.id].ok} role="status">{notes[u.id].text}</p>{/if}
      </li>
    {/each}
  </ul>
</section>

<style>
  .tray {
    margin: 0 0 10px;
    padding: 10px 14px 12px;
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    background: color-mix(in oklab, var(--bg-rail) 55%, var(--bg));
  }
  .tray-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
  }
  h2 {
    margin: 0 0 6px;
    font-weight: 400;
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .done {
    min-height: 28px;
    font-size: 12.5px;
    color: var(--ink-2);
    border-bottom: 1px solid var(--line);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(220px, 340px);
    gap: 4px 16px;
    align-items: center;
    padding: 6px 0;
    border-top: 1px solid var(--line-soft);
  }
  @media (max-width: 760px) {
    li {
      grid-template-columns: 1fr;
    }
  }
  .who {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
    min-width: 0;
  }
  .ttl {
    font-family: var(--serif);
    font-size: 14px;
    color: var(--ink);
  }
  .cue {
    font-family: var(--serif);
    font-style: italic;
    font-size: 11px;
    color: var(--ink-3);
  }
  .syn {
    flex-basis: 100%;
    font-size: 12px;
    color: var(--ink-3);
  }
  .set {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  input {
    flex: 1;
    min-width: 0;
    min-height: 30px;
    background: transparent;
    border: 0;
    border-bottom: 1px solid var(--line);
    padding: 3px 1px;
    font-family: 'IBM Plex Mono', ui-monospace, monospace;
    font-size: 12.5px;
    color: var(--ink);
  }
  input:focus {
    outline: none;
    border-bottom-color: var(--akari);
  }
  .place {
    min-height: 30px;
    font-size: 12.5px;
    color: var(--akari);
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 50%, transparent);
  }
  .place:disabled {
    color: var(--ink-3);
    border-bottom-color: var(--line);
  }
  .note {
    grid-column: 1 / -1;
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 12.5px;
    color: var(--ink-2);
  }
  .note.bad {
    color: var(--shu);
  }
  .empty {
    margin: 0;
    font-family: var(--serif);
    font-style: italic;
    color: var(--ink-3);
  }
  .vh {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
