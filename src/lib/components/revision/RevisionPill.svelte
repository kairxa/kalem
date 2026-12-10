<script lang="ts">
  import { slotOf } from '../../editor/extensions/revision';
  import { t } from '../../i18n';
  import { revision } from '../../stores/revision.svelte';
  import { settings } from '../../stores/settings.svelte';
  import RowMenu, { type MenuItem } from '../binder/RowMenu.svelte';

  let {
    scene,
    testid = 'revision-pill',
    inert = false,
    compact = false,
    idleLabel,
    beforeOpen,
  }: {
    scene: boolean;
    testid?: string;
    inert?: boolean;
    compact?: boolean;
    idleLabel?: string;
    beforeOpen?: (button: HTMLElement) => Promise<void>;
  } = $props();

  const INKS = ['var(--rev-1)', 'var(--rev-2)', 'var(--rev-3)', 'var(--rev-4)'];
  let menu = $state(false);
  let pill = $state<HTMLButtonElement>();
  const n = $derived(revision.status.current);
  const show = $derived(settings.revisionMarks);
  const label = $derived(n !== null ? t('revision.pill', { n }) : (idleLabel ?? t('revision.pillNone')));

  function items(): MenuItem[] {
    const round = n;
    const out: MenuItem[] = [
      {
        id: 'show',
        label: t('revision.show'),
        testid: 'revision-show',
        checked: round !== null && show,
        disabled: round === null,
        swatch: round !== null ? INKS[slotOf(round) - 1] : undefined,
        run: () => revision.setShow(!show),
      },
      { id: 'start', label: t('revision.start', { n: (round ?? 0) + 1 }), testid: 'revision-start', separator: true, run: () => revision.confirmStart() },
    ];
    if (round !== null && scene) out.push({ id: 'compare', label: t('revision.compare', { n: round }), testid: 'revision-compare', run: () => void revision.openCompare() });
    if (round !== null) out.push({ id: 'end', label: t('revision.end'), testid: 'revision-end', separator: true, run: () => void revision.confirmEnd() });
    return out;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'ArrowDown' && !menu) {
      e.preventDefault();
      menu = true;
    }
  }
</script>

<span class="wrap">
  <button
    bind:this={pill}
    class="pill"
    class:none={n === null}
    class:compact
    data-testid={testid}
    data-round={n ?? ''}
    data-show={show ? 'true' : 'false'}
    aria-haspopup="menu"
    aria-expanded={menu}
    title={t('revision.menuLabel')}
    aria-label={label}
    {inert}
    tabindex={beforeOpen ? -1 : undefined}
    style:--c={n !== null ? INKS[slotOf(n) - 1] : undefined}
    onmousedown={(e) => { if (beforeOpen) e.preventDefault(); }}
    onclick={async (e) => {
      if (beforeOpen) await beforeOpen(e.currentTarget);
      menu = !menu;
    }}
    {onkeydown}
  >
    <i aria-hidden="true"></i><span class="txt">{label}</span>
  </button>
  {#if menu}
    <RowMenu
      label={t('revision.menuLabel')}
      testid="revision-menu"
      items={items()}
      onclose={(reason) => {
        menu = false;
        if (reason !== 'scroll') pill?.focus();
      }}
    />
  {/if}
</span>

<style>
  .wrap {
    position: relative;
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 2px 8px 2px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-pill);
    color: var(--ink-2);
    font-size: 12px;
    letter-spacing: 0.02em;
    line-height: 16px;
    white-space: nowrap;
  }
  .pill:hover,
  .pill[aria-expanded='true'] {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .pill:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .pill i {
    width: 7px;
    height: 7px;
    border-radius: 2px;
    background: var(--c);
  }
  .pill.none {
    color: var(--ink-3);
  }
  .pill.none i {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--ink-3);
  }
  .wrap :global(.menu) {
    right: 0;
  }
  @media (max-width: 900px) {
    .pill.compact {
      padding: 6px;
    }
    .pill.compact .txt {
      display: none;
    }
  }
</style>
