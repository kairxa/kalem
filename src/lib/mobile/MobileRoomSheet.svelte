<script lang="ts">
  import { tick } from 'svelte';
  import Icon from '../components/ui/Icon.svelte';
  import { t, type MessageKey } from '../i18n';
  import { codex } from '../stores/codex.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { project } from '../stores/project.svelte';
  import { activeRoom, type Room } from '../stores/spine';
  import { ui } from '../stores/ui.svelte';
  import { mobile } from './hooks.svelte';
  import { ROOM_META } from './spineFormat';

  let { onroom }: { onroom: (room: Room) => void } = $props();

  const ROOM_ITEMS: { id: Room; hint: MessageKey }[] = [
    { id: 'write', hint: 'mobile.roomHintWrite' },
    { id: 'board', hint: 'mobile.roomHintBoard' },
    { id: 'plot', hint: 'mobile.roomHintPlot' },
    { id: 'codex', hint: 'mobile.roomHintCodex' },
    { id: 'history', hint: 'mobile.roomHintHistory' },
  ];

  let sheetEl = $state<HTMLElement>();
  let opener: HTMLElement | null = null;
  const codexDesk = $derived(ui.view === 'write' && codex.isEntry(editorSession.activeId));
  const currentRoom = $derived(activeRoom({ view: ui.view, codexDesk }));

  $effect(() => {
    if (mobile.roomMenuOpen) {
      opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      void tick().then(() => {
        const current =
          sheetEl?.querySelector<HTMLElement>('button[aria-current="page"]') ??
          sheetEl?.querySelector<HTMLElement>('button:not([disabled])');
        (current ?? sheetEl)?.focus({ preventScroll: true });
      });
    } else if (opener && opener.isConnected) {
      const target = opener;
      opener = null;
      void tick().then(() => target.focus({ preventScroll: true }));
    }
  });

  function choose(room: Room): void {
    opener = null;
    mobile.closeRoomMenu();
    mobile.closeNotYet();
    onroom(room);
  }

  function onKeydown(e: KeyboardEvent): void {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      mobile.closeRoomMenu();
      return;
    }
    if (e.key !== 'Tab' || !sheetEl) return;
    const focusables = Array.from(sheetEl.querySelectorAll<HTMLElement>('button:not([disabled])')).filter(
      (el) => el.offsetParent !== null,
    );
    if (!focusables.length) return;
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const cur = document.activeElement;
    if (e.shiftKey && (cur === first || cur === sheetEl || !sheetEl.contains(cur))) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && (cur === last || cur === sheetEl || !sheetEl.contains(cur))) {
      e.preventDefault();
      first.focus();
    }
  }
</script>

{#if mobile.roomMenuOpen && project.info}
  <div class="m-room-scrim" role="presentation" data-testid="mobile-room-scrim" onclick={() => mobile.closeRoomMenu()}></div>
  <div
    class="m-room-sheet"
    class:phone-land={mobile.form === 'phone-land'}
    bind:this={sheetEl}
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    aria-label={t('nav.rooms')}
    data-testid="mobile-room-menu"
    onkeydown={onKeydown}
  >
    <header class="m-room-head">
      <span class="m-room-kicker">{t('nav.rooms')}</span>
      <button
        type="button"
        class="m-room-close"
        aria-label={t('mobile.closeSheet')}
        data-testid="mobile-room-close"
        onclick={() => mobile.closeRoomMenu()}
      >
        <Icon name="close" size={16} />
      </button>
    </header>
    <div class="m-room-list" role="group" aria-label={t('view.switch')}>
      {#each ROOM_ITEMS as item (item.id)}
        {@const meta = ROOM_META[item.id]}
        {@const on = currentRoom === item.id && !mobile.notYetView}
        <button
          type="button"
          class="m-room-item"
          class:on
          aria-current={on ? 'page' : undefined}
          data-testid="view-tab-{item.id}"
          onclick={() => choose(item.id)}
        >
          <span class="m-room-ic" aria-hidden="true"><Icon name={meta.icon} size={16} /></span>
          <span class="m-room-copy">
            <span class="m-room-name">{t(meta.label)}</span>
            <span class="m-room-hint">{t(item.hint)}</span>
          </span>
        </button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .m-room-scrim {
    position: fixed;
    inset: 0;
    z-index: 27;
    background: color-mix(in srgb, var(--bg) 52%, transparent);
    animation: m-room-fade 0.16s var(--ease);
  }
  .m-room-sheet {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: var(--kb, 0px);
    z-index: 28;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    box-shadow: 0 -16px 40px -20px var(--shadow);
    padding: 6px 8px calc(10px + var(--safe-bottom-eff, 0px));
    outline: none;
    animation: m-room-up 0.2s var(--ease);
  }
  .m-room-sheet.phone-land {
    left: calc(72px + var(--safe-left, 0px) + 8px);
    right: auto;
    bottom: calc(12px + var(--kb, 0px) + var(--safe-bottom-eff, 0px));
    width: 240px;
    max-height: calc(100dvh - var(--kb, 0px) - var(--safe-top, 0px) - var(--safe-bottom-eff, 0px) - 24px);
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    padding: 6px 8px 8px;
    box-shadow: 0 18px 40px -18px var(--shadow);
    animation: m-room-pop 0.18s var(--ease);
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='trailing']) .m-room-sheet:not(.phone-land) {
    left: auto;
    right: calc(var(--duo-rail-w, var(--safe-right, 84px)) + 8px);
    bottom: calc(12px + var(--kb, 0px) + var(--safe-bottom-eff, 0px));
    width: 232px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    padding: 6px 8px 8px;
    animation: m-room-pop 0.18s var(--ease);
  }
  :global(html[data-platform='ios'][data-mobile-form='phone'][data-duo-rail='leading']) .m-room-sheet:not(.phone-land) {
    left: calc(var(--duo-rail-w, var(--safe-left, 84px)) + 8px);
    right: auto;
    bottom: calc(12px + var(--kb, 0px) + var(--safe-bottom-eff, 0px));
    width: 232px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sheet-float);
    padding: 6px 8px 8px;
    animation: m-room-pop 0.18s var(--ease);
  }
  .m-room-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 0 2px 2px 10px;
  }
  .m-room-kicker {
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .m-room-close {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
  .m-room-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .m-room-item {
    position: relative;
    width: 100%;
    min-height: 48px;
    padding: 6px 12px 6px 14px;
    border-radius: var(--radius-lg);
    display: flex;
    align-items: center;
    gap: 12px;
    text-align: left;
    color: var(--ink-2);
    -webkit-tap-highlight-color: transparent;
  }
  .m-room-item.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-room-item.on::before {
    content: '';
    position: absolute;
    left: 4px;
    top: 50%;
    transform: translateY(-50%);
    width: 2px;
    height: 20px;
    border-radius: 2px;
    background: var(--akari);
  }
  .m-room-item:focus-visible,
  .m-room-close:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .m-room-ic {
    display: grid;
    place-items: center;
    color: inherit;
    flex: none;
  }
  .m-room-copy {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .m-room-name {
    font-size: 14px;
    line-height: 1.25;
    color: inherit;
  }
  .m-room-hint {
    font-size: 11.5px;
    line-height: 1.25;
    color: var(--ink-3);
  }
  @keyframes m-room-fade {
    from { opacity: 0; }
  }
  @keyframes m-room-up {
    from { opacity: 0; transform: translateY(18px); }
  }
  @keyframes m-room-pop {
    from { opacity: 0; transform: translateY(8px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .m-room-scrim,
    .m-room-sheet {
      animation: none;
    }
  }
</style>
