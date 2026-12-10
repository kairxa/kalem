<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { t } from '../../i18n';
  import { isoOfDate, longDate, monthGrid, monthTitle, parseUserDate, shiftDay, shiftMonth, splitIso, weekdayNames } from '../../i18n/dates';
  import Icon from './Icon.svelte';

  let {
    value,
    iso,
    inputId,
    testid,
    label,
    placeholder,
    invalid = false,
    describedby,
    autofocus = false,
    oninput,
    onkeydown,
    onfocus,
    onblur,
    onpick,
  }: {
    value: string;
    iso: string | null;
    inputId: string;
    testid?: string;
    label?: string;
    placeholder?: string;
    invalid?: boolean;
    describedby?: string;
    autofocus?: boolean;
    oninput: (e: Event & { currentTarget: HTMLInputElement }) => void;
    onkeydown: (e: KeyboardEvent) => void;
    onfocus: () => void;
    onblur: () => void;
    onpick: (iso: string | null) => void;
  } = $props();

  const POP_W = 264;
  const GAP = 6;

  let wrap = $state<HTMLSpanElement>();
  let input = $state<HTMLInputElement>();
  let toggle = $state<HTMLButtonElement>();
  let pop = $state<HTMLDivElement>();
  let open = $state(false);
  let focused = $state(isoOfDate(new Date()));
  let place = $state({ top: 0, left: 0 });

  const today = $derived(isoOfDate(new Date()));
  const shown = $derived(splitIso(focused) ?? [2026, 1, 1]);
  const weeks = $derived(monthGrid(shown[0], shown[1]));
  const weekdays = $derived(weekdayNames());

  $effect(() => {
    if (autofocus && input) input.focus();
  });

  async function show() {
    focused = (iso && splitIso(iso) ? iso : null) ?? parseUserDate(value) ?? today;
    open = true;
    await tick();
    position();
    focusDay();
    document.addEventListener('pointerdown', onOutside, true);
    window.addEventListener('resize', position);
    window.addEventListener('scroll', onScroll, true);
  }

  function close(refocus: boolean) {
    if (!open) return;
    open = false;
    unlisten();
    if (refocus) toggle?.focus({ preventScroll: true });
  }

  function unlisten() {
    document.removeEventListener('pointerdown', onOutside, true);
    window.removeEventListener('resize', position);
    window.removeEventListener('scroll', onScroll, true);
  }
  onDestroy(unlisten);

  function position() {
    if (!wrap) return;
    const r = wrap.getBoundingClientRect();
    const h = pop?.offsetHeight ?? 0;
    const overflowsBelow = h > 0 && r.bottom + GAP + h > window.innerHeight - 8;
    const margin = wrap.closest<HTMLElement>('.margin');
    if (margin && overflowsBelow) {
      const mr = margin.getBoundingClientRect();
      if (mr.left >= POP_W + 24) {
        const left = Math.max(12, Math.round(mr.left - POP_W - 12));
        const top = Math.max(12, Math.min(Math.round(r.top - 8), window.innerHeight - h - 12));
        place = { top, left };
        return;
      }
    }
    const left = Math.max(8, Math.min(r.right - POP_W + 6, window.innerWidth - POP_W - 8));
    let top = r.bottom + GAP;
    if (overflowsBelow) {
      const aboveTop = wrap.closest('.field')?.getBoundingClientRect().top ?? r.top;
      top = Math.max(8, aboveTop - h - GAP);
    }
    place = { top, left };
  }

  function onScroll(e: Event) {
    if (!pop?.contains(e.target as Node)) position();
  }

  function onOutside(e: PointerEvent) {
    if (!wrap?.contains(e.target as Node)) close(false);
  }

  function onfocusout(e: FocusEvent) {
    const to = e.relatedTarget as Node | null;
    if (open && to && !wrap?.contains(to)) close(false);
  }

  async function focusDay() {
    await tick();
    if (open) position();
    pop?.querySelector<HTMLElement>(`[data-testid="date-day"][data-date="${focused}"]`)?.focus({ preventScroll: true });
  }

  function pick(day: string | null) {
    close(false);
    onpick(day);
    input?.focus({ preventScroll: true });
  }

  function move(next: string) {
    focused = next;
    void focusDay();
  }

  function onGridKey(e: KeyboardEvent) {
    const steps: Record<string, () => string> = {
      ArrowLeft: () => shiftDay(focused, -1),
      ArrowRight: () => shiftDay(focused, 1),
      ArrowUp: () => shiftDay(focused, -7),
      ArrowDown: () => shiftDay(focused, 7),
      PageUp: () => shiftMonth(focused, e.shiftKey ? -12 : -1),
      PageDown: () => shiftMonth(focused, e.shiftKey ? 12 : 1),
    };
    if (steps[e.key]) {
      e.preventDefault();
      move(steps[e.key]());
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      pick(focused);
    }
  }

  function onInputKey(e: KeyboardEvent) {
    if (e.altKey && e.key === 'ArrowDown' && !open) {
      e.preventDefault();
      void show();
      return;
    }
    onkeydown(e);
  }

  function onPopKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') {
      e.preventDefault();
      close(true);
    }
  }
</script>

<span class="date" bind:this={wrap} {onfocusout}>
  <input
    id={inputId}
    class="ctl"
    class:invalid
    bind:this={input}
    type="text"
    autocomplete="off"
    spellcheck="false"
    data-testid={testid || undefined}
    data-date-iso={iso ?? ''}
    aria-label={label}
    aria-invalid={invalid || undefined}
    aria-describedby={describedby}
    {placeholder}
    {value}
    {onfocus}
    {onblur}
    {oninput}
    onkeydown={onInputKey}
  />
  <button
    type="button"
    class="cal"
    class:on={open}
    bind:this={toggle}
    data-testid="date-picker-toggle"
    aria-label={t('date.pick')}
    title={t('date.pick')}
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-controls="{inputId}-cal"
    onclick={() => (open ? close(true) : void show())}
  >
    <Icon name="calendar" size={13} />
  </button>
  {#if open}
    <div
      class="pop"
      id="{inputId}-cal"
      role="dialog" data-chrome="popover"
      tabindex="-1"
      aria-label={t('date.pick')}
      data-testid="date-picker"
      bind:this={pop}
      style:top="{place.top}px"
      style:left="{place.left}px"
      style:width="{POP_W}px"
      onkeydown={onPopKey}
    >
      <div class="head">
        <button type="button" class="nav prev" data-testid="date-prev" aria-label={t('date.prevMonth')} title={t('date.prevMonth')} onclick={() => move(shiftMonth(focused, -1))}>
          <Icon name="chev" size={12} />
        </button>
        <span class="title" id="{inputId}-cal-title" aria-live="polite">{monthTitle(shown[0], shown[1])}</span>
        <button type="button" class="nav" data-testid="date-next" aria-label={t('date.nextMonth')} title={t('date.nextMonth')} onclick={() => move(shiftMonth(focused, 1))}>
          <Icon name="chev" size={12} />
        </button>
      </div>
      <table role="grid" aria-labelledby="{inputId}-cal-title" onkeydown={onGridKey}>
        <thead>
          <tr>
            {#each weekdays as [short, long] (long)}
              <th scope="col" abbr={long}>{short}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each weeks as week (week[0])}
            <tr>
              {#each week as day (day)}
                <td
                  role="gridcell"
                  class:out={splitIso(day)?.[1] !== shown[1]}
                  class:today={day === today}
                  tabindex={day === focused ? 0 : -1}
                  aria-selected={day === iso}
                  aria-current={day === today ? 'date' : undefined}
                  aria-label={longDate(day)}
                  data-testid="date-day"
                  data-date={day}
                  onclick={() => pick(day)}
                >
                  {Number(day.slice(8))}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
      <div class="foot">
        <button type="button" class="link" data-testid="date-today" onclick={() => pick(today)}>{t('date.today')}</button>
        <button type="button" class="link" data-testid="date-clear" onclick={() => pick(null)}>{t('date.clear')}</button>
      </div>
    </div>
  {/if}
</span>

<style>
  .date {
    position: relative;
    display: block;
  }
  .ctl {
    display: block;
    min-width: 0;
    height: 26px;
    padding: 0 26px 0 6px;
    margin: 0 -6px;
    width: calc(100% + 12px);
    background: transparent;
    border: 1px solid transparent;
    border-radius: 4px;
    color: var(--ink-2);
    font-size: 14px;
    outline: none;
    transition:
      border-color 0.2s,
      background-color 0.2s;
  }
  .ctl::placeholder {
    color: var(--ink-3);
  }
  .ctl:hover {
    border-color: var(--line-soft);
  }
  .ctl:focus {
    border-color: color-mix(in oklch, var(--akari) 55%, transparent);
    box-shadow: 0 0 0 calc(var(--focus-ring-width, 1px) - 1px) var(--focus-ring);
    background: var(--bg);
    color: var(--ink);
  }
  .ctl.invalid {
    border-color: color-mix(in oklch, var(--shu) 70%, transparent);
  }
  .cal {
    position: absolute;
    right: -4px;
    top: 50%;
    width: 22px;
    height: 20px;
    margin-top: -10px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
    opacity: 0;
    transition: opacity 0.2s;
  }
  .date:hover .cal,
  .date:focus-within .cal,
  .cal.on {
    opacity: 1;
  }
  .cal:hover,
  .cal.on {
    color: var(--ink);
    background: var(--bg-hover);
  }
  .cal:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }

  .pop {
    position: fixed;
    z-index: 60;
    padding: 10px 10px 8px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow:
      0 0 0 2px var(--bg),
      0 18px 40px -20px var(--shadow);
    color: var(--ink-2);
    font-size: 13px;
    cursor: default;
    animation: pop-in 0.16s var(--ease);
  }
  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 6px;
  }
  .title {
    font-family: var(--serif);
    font-size: 15px;
    color: var(--ink);
  }
  .nav {
    width: 26px;
    height: 24px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-3);
  }
  .nav.prev :global(svg) {
    transform: rotate(180deg);
  }
  .nav:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    table-layout: fixed;
  }
  th {
    font-weight: 400;
    font-size: 11px;
    letter-spacing: 0.04em;
    color: var(--ink-3);
    padding: 2px 0 6px;
    border-bottom: 1px solid var(--line-soft);
  }
  td {
    position: relative;
    height: 30px;
    text-align: center;
    border-radius: 6px;
    cursor: pointer;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
  }
  td.out {
    color: var(--ink-3);
  }
  td:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  td.today::after {
    content: '';
    position: absolute;
    left: 50%;
    bottom: 4px;
    width: 10px;
    height: 1px;
    transform: translateX(-50%);
    border-radius: 1px;
    background: var(--ink-3);
  }
  td[aria-selected='true'] {
    background: color-mix(in oklch, var(--akari) 24%, var(--bg-raise));
    box-shadow: inset 0 0 0 1px color-mix(in oklch, var(--akari) 70%, transparent);
    color: var(--ink);
  }
  td.today[aria-selected='true']::after {
    background: var(--akari);
  }
  td:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: -1px;
  }
  .foot {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    padding-top: 6px;
    border-top: 1px solid var(--line-soft);
  }
  .link {
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    font-size: 12px;
    letter-spacing: 0.04em;
    color: var(--ink-2);
  }
  .link:hover {
    background: var(--bg-hover);
    color: var(--ink);
  }
  .link:focus-visible,
  .nav:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  @keyframes pop-in {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .ctl,
    .cal {
      transition: none;
    }
    .pop {
      animation: none;
    }
  }
</style>
