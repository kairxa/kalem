<script lang="ts">
  import { tick } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { mobile } from '../../mobile/hooks.svelte';
  import { names, type NameRow } from '../../stores/names.svelte';
  import { ui } from '../../stores/ui.svelte';
  import RowMenu, { type MenuCloseReason, type MenuItem } from '../binder/RowMenu.svelte';
  import Icon from '../ui/Icon.svelte';
  import { clashAria, clashAskText, clashBadge, createFromName, cultureLabel, nameClash, nativeOf } from './names';

  let { row, tabindex = -1 }: { row: NameRow; tabindex?: number } = $props();
  const inner = $derived(tabindex === 0 ? 0 : -1);

  const PART: Record<string, MessageKey> = { given: 'names.part.given', family: 'names.part.family', single: 'names.part.single' };
  const VERTICAL_NATIVE = /^[\u3040-\u30ff\u3400-\u9fff\uac00-\ud7af\s]+$/;
  const name = $derived(row.name);
  const native = $derived(nativeOf(name));
  const verticalNative = $derived(!!native && VERTICAL_NATIVE.test(native));
  const verticalGlyphs = $derived(verticalNative && native ? [...native.replace(/\s+/g, '')] : []);
  const clash = $derived(nameClash(name));
  const starred = $derived(names.starred(name.display));
  let askingFor = $state<string | null>(null);
  const asking = $derived(askingFor === name.display);
  let moreOpen = $state(false);
  let handoffToAsk = false;
  let askOpener: HTMLButtonElement | undefined;
  let rowEl = $state<HTMLLIElement>();
  let moreBtn = $state<HTMLButtonElement>();
  let createBtn = $state<HTMLButtonElement>();
  let cancelBtn = $state<HTMLButtonElement>();

  function requestCreate(opener?: HTMLButtonElement) {
    if (clash) {
      askOpener = opener;
      handoffToAsk = true;
      askingFor = name.display;
      void tick().then(() => {
        handoffToAsk = false;
        cancelBtn?.focus();
      });
      return;
    }
    askingFor = null;
    void createFromName(name);
  }

  function confirmCreate() {
    askingFor = null;
    askOpener = undefined;
    void createFromName(name);
  }

  function cancelAsk() {
    askingFor = null;
    (askOpener ?? (mobile.active ? moreBtn : createBtn))?.focus();
    askOpener = undefined;
  }

  function closeMore(reason?: MenuCloseReason) {
    moreOpen = false;
    if (reason === 'outside' || reason === 'scroll') return;
    queueMicrotask(() => {
      if (!handoffToAsk && !asking && !ui.familyPanel) moreBtn?.focus();
    });
  }

  function moreItems(): MenuItem[] {
    return [
      {
        id: 'reroll',
        label: t('names.menuReroll'),
        run: () => {
          askingFor = null;
          void names.reroll(row.key);
        },
      },
      { id: 'copy', label: t('names.menuCopy'), run: () => void names.copy(name.display) },
      {
        id: 'family',
        label: t('family.button'),
        run: () => {
          ui.familyPanel = { person: name, entry: null, opener: moreBtn ?? null };
        },
      },
      {
        id: 'create',
        label: t('names.menuCreate'),
        run: () => requestCreate(moreBtn),
      },
    ];
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex (a roving stop: ↑/↓ move between the rows) -->
<li
  bind:this={rowEl}
  class="row"
  class:starred
  class:has-spine={verticalNative}
  class:menu-open={moreOpen}
  data-row
  data-testid="name-row"
  data-display={name.display}
  data-culture={name.culture}
  {tabindex}
  onfocusout={(e) => {
    if (asking && !mobile.active && !rowEl?.contains(e.relatedTarget as Node | null)) askingFor = null;
  }}
>
  <div class="slip-body">
    <div class="meta-line">
      <span class="culture">{cultureLabel(name)}</span>
      {#if clash}
        <span class="clash" role="img" data-testid="name-clash" aria-label={clashAria(clash)} title={clashAria(clash)}>
          <Icon name="codex" size={11} />
          <span class="clash-lbl" aria-hidden="true">{clashBadge(clash)}</span>
        </span>
      {/if}
    </div>
    <span class="display">
      {#each name.parts as part, i (i)}
        {@const locked = row.locked.includes(i)}
        <span class="part" class:locked data-testid="name-part" data-part={part.kind}
          ><button
            class="lock"
            data-testid="name-part-lock" tabindex={inner}
            aria-pressed={locked}
            aria-label={t('names.lock', { part: `${t(PART[part.kind])} ${part.text}` })}
            title={t('names.lock', { part: t(PART[part.kind]) })}
            onclick={() => names.toggleLock(row.key, i)}
            >{part.text}{#if locked}<Icon name="lock" size={10} class="pad" />{/if}</button
          ></span
        >
      {/each}
    </span>
    {#if native && !verticalNative}<span class="native" dir="auto" lang={name.culture.split('+')[0]}>{native}</span>{/if}
    <span class="tools">
      {#if mobile.active}
        {#if mobile.isPhone}
          <button
            class="tool"
            data-testid="name-copy"
            tabindex={inner}
            aria-label={t('names.copy', { name: name.display })}
            title={t('names.copy', { name: name.display })}
            onclick={() => void names.copy(name.display)}
          >
            <Icon name="copy" size={15} />
          </button>
          <button
            bind:this={createBtn}
            class="tool create"
            class:asking
            data-testid="name-create-entry"
            tabindex={inner}
            aria-label={t('names.createEntry', { name: name.display })}
            title={t('names.createEntry', { name: name.display })}
            onclick={() => requestCreate(createBtn)}
          >
            <Icon name="person" size={15} /><Icon name="plus" size={8} class="plus" />
          </button>
        {/if}
        <button
          class="tool star"
          data-testid="name-star" tabindex={inner}
          aria-pressed={starred}
          aria-label={t('names.star', { name: name.display })}
          title={t('names.star', { name: name.display })}
          onclick={() => void names.toggleStar(name)}
        >
          <Icon name="star" size={14} />
        </button>
        <span class="more-wrap">
          <button
            bind:this={moreBtn}
            class="tool"
            data-testid="name-more" tabindex={inner}
            aria-haspopup="menu"
            aria-expanded={moreOpen}
            aria-label={t('names.moreActions', { name: name.display })}
            onclick={() => (moreOpen = !moreOpen)}
          >
            <Icon name="more" size={14} />
          </button>
          {#if moreOpen}
            <RowMenu
              label={t('names.moreActions', { name: name.display })}
              testid="name-more-menu"
              items={moreItems()}
              onclose={closeMore}
            />
          {/if}
        </span>
      {:else}
        <span class="quick-tools">
          <button class="tool" data-testid="name-reroll" tabindex={inner} aria-label={t('names.reroll', { name: name.display })} title={t('names.reroll', { name: name.display })} onclick={() => void names.reroll(row.key)}>
            <Icon name="reroll" size={13} />
          </button>
          <button class="tool" data-testid="name-copy" tabindex={inner} aria-label={t('names.copy', { name: name.display })} title={t('names.copy', { name: name.display })} onclick={() => void names.copy(name.display)}>
            <Icon name="copy" size={13} />
          </button>
          <button
            class="tool"
            data-testid="name-family" tabindex={inner}
            aria-label={t('family.openFor', { name: name.display })}
            title={t('family.button')}
            onclick={(e) => (ui.familyPanel = { person: name, entry: null, opener: e.currentTarget })}
          >
            <Icon name="family" size={13} />
          </button>
          <button
            bind:this={createBtn}
            class="tool create"
            class:asking
            data-testid="name-create-entry" tabindex={inner}
            aria-label={t('names.createEntry', { name: name.display })}
            title={t('names.createEntry', { name: name.display })}
            onclick={() => requestCreate(createBtn)}
          >
            <Icon name="person" size={13} /><Icon name="plus" size={8} class="plus" />
          </button>
        </span>
        <span class="more-wrap">
          <button
            bind:this={moreBtn}
            class="tool more"
            data-testid="name-more" tabindex={inner}
            aria-haspopup="menu"
            aria-expanded={moreOpen}
            aria-label={t('names.moreActions', { name: name.display })}
            title={t('names.moreActions', { name: name.display })}
            onclick={() => (moreOpen = !moreOpen)}
          >
            <Icon name="more" size={13} />
          </button>
          {#if moreOpen}
            <RowMenu
              label={t('names.moreActions', { name: name.display })}
              testid="name-more-menu"
              items={moreItems()}
              onclose={closeMore}
            />
          {/if}
        </span>
        <button
          class="tool star"
          data-testid="name-star" tabindex={inner}
          aria-pressed={starred}
          aria-label={t('names.star', { name: name.display })}
          title={t('names.star', { name: name.display })}
          onclick={() => void names.toggleStar(name)}
        >
          <Icon name="star" size={13} />
        </button>
      {/if}
    </span>
    {#if asking && clash}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="ask"
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            cancelAsk();
          }
        }}
      >
        <span class="ask-msg" role="status">{clashAskText(clash)}</span>
        <span class="ask-acts">
          <button class="ask-btn primary" data-testid="name-clash-confirm" tabindex={inner} onclick={confirmCreate}>
            {t('names.createConfirm')}
          </button>
          <button bind:this={cancelBtn} class="ask-btn" data-testid="name-clash-cancel" tabindex={inner} onclick={cancelAsk}>
            {t('confirm.cancel')}
          </button>
        </span>
      </div>
    {/if}
  </div>
  {#if verticalNative}
    <span class="native spine-col" lang={name.culture.split('+')[0]}>
      <span class="visually-hidden">{native}</span>
      {#each verticalGlyphs as ch, gi (gi)}
        <span class="spine-ch" aria-hidden="true">{ch}</span>
      {/each}
    </span>
  {/if}
</li>

<style>
  .row {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: auto 1fr auto auto;
    align-content: start;
    gap: 3px 8px;
    padding: 8px 12px 10px;
    background: var(--bg-raise);
    border: 1px solid var(--line-soft);
    border-top: 1px dashed color-mix(in srgb, var(--ink-3) 40%, var(--line));
    border-radius: 3px;
    box-shadow: 0 8px 18px -16px var(--shadow);
    outline: none;
    overflow: hidden;
    transition: border-color 0.18s, background-color 0.18s;
  }
  .row.has-spine {
    grid-template-columns: minmax(0, 1fr) 40px;
    grid-template-rows: auto 1fr auto;
  }
  .row.menu-open {
    overflow: visible;
    z-index: 5;
  }
  .row:hover,
  .row:focus-within,
  .row.menu-open {
    background: var(--bg-hover);
    border-color: var(--line);
  }
  .row.starred {
    border-top: 1px solid var(--akari);
    border-color: color-mix(in oklch, var(--akari) 45%, var(--line-soft));
    border-top-color: var(--akari);
    box-shadow:
      inset 0 1px 0 var(--akari),
      0 8px 18px -16px var(--shadow);
  }
  .row.starred .spine-col {
    box-shadow: inset 1px 0 0 var(--line-soft);
  }
  .row:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .slip-body {
    display: contents;
  }
  .meta-line {
    grid-row: 1;
    grid-column: 1 / -1;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    padding-right: 54px;
    min-height: 22px;
  }
  .ask {
    grid-row: 4;
    grid-column: 1 / -1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
    color: var(--ink-2);
    line-height: 1.35;
  }
  .row.has-spine .ask {
    grid-row: 3;
  }
  .ask-msg {
    text-wrap: pretty;
  }
  .ask-acts {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }
  .ask-btn {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-height: 26px;
    padding: 0 8px;
    border-radius: var(--radius-btn);
    font-size: 12px;
    color: var(--ink-2);
  }
  .ask-btn:hover {
    color: var(--ink);
  }
  .ask-btn.primary {
    padding: 0 11px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    color: var(--akari);
  }
  .ask-btn.primary:hover,
  .ask-btn.primary:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .ask-btn:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .display {
    grid-row: 2;
    grid-column: 1 / -1;
    align-self: start;
    font-family: var(--serif);
    font-size: 20px;
    line-height: 1.2;
    color: var(--ink);
    display: inline-flex;
    flex-wrap: wrap;
    column-gap: 0.28em;
    row-gap: 2px;
  }
  .row.has-spine .display {
    grid-column: 1;
  }
  .part {
    position: relative;
    display: inline-flex;
    align-items: baseline;
  }
  .lock {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    margin: 0;
    margin-inline: -2px;
    padding: 0 2px 1px;
    border-radius: 3px 3px 0 0;
    border-bottom: 1px dotted color-mix(in srgb, var(--ink-3) 45%, transparent);
    font: inherit;
    color: inherit;
    transition: border-color 0.15s;
  }
  .row:hover .lock,
  .lock:hover,
  .lock:focus-visible {
    border-bottom-color: color-mix(in srgb, var(--ink-2) 72%, transparent);
  }
  .lock[aria-pressed='true'] {
    border-bottom: 1px solid color-mix(in oklch, var(--akari) 75%, transparent);
  }
  .lock :global(.pad) {
    color: var(--akari);
  }
  .slip-body > .native {
    grid-row: 3;
    grid-column: 1 / -1;
    font-size: 14.5px;
    line-height: 1.36;
    color: var(--ink-2);
  }
  .spine-col {
    grid-row: 2;
    grid-column: 2;
    align-self: stretch;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    margin: 0 -12px -10px 0;
    padding: 6px 4px;
    border-top: 1px solid var(--line-soft);
    box-shadow: inset 1px 0 0 var(--line-soft);
    background: color-mix(in srgb, var(--ink) 5%, var(--bg-raise));
  }
  .row:has(.ask) .spine-col {
    margin-bottom: 0;
    border-bottom: 1px solid var(--line-soft);
  }
  .spine-ch {
    font-family: var(--serif);
    font-size: 13.5px;
    line-height: 1;
    color: var(--ink-2);
  }
  .culture {
    font-size: 12px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--ink-3);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .clash {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--kaki);
    font-size: 12px;
    line-height: 1;
    white-space: nowrap;
    flex: none;
  }
  .tools {
    grid-row: 1;
    grid-column: 1 / -1;
    justify-self: end;
    align-self: center;
    position: relative;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 1px;
    margin-right: -4px;
  }
  .quick-tools {
    display: inline-flex;
    align-items: center;
    gap: 1px;
  }
  .tool {
    position: relative;
    width: 24px;
    height: 22px;
    display: grid;
    place-items: center;
    border-radius: var(--radius-sm);
    color: var(--ink-2);
    opacity: 0.85;
    transition: opacity 0.15s, background-color 0.15s, color 0.15s;
  }
  .more-wrap {
    position: relative;
    display: inline-flex;
  }
  .more-wrap :global(.menu) {
    right: 0;
  }
  @media (hover: hover) {
    .quick-tools .tool {
      opacity: 0;
    }
    .tool.more,
    .tool.star:not([aria-pressed='true']) {
      opacity: 0.85;
      color: var(--ink-3);
    }
    .row:hover .tools,
    .row:focus-within .tools,
    .row.menu-open .tools,
    .row:has(.tool.asking) .tools {
      padding-left: 18px;
      background: linear-gradient(to right, transparent, var(--bg-hover) 16px, var(--bg-hover));
    }
    .row:hover .tool.more,
    .row:focus-within .tool.more,
    .row.menu-open .tool.more,
    .row:hover .tool.star:not([aria-pressed='true']),
    .row:focus-within .tool.star:not([aria-pressed='true']),
    .row.menu-open .tool.star:not([aria-pressed='true']) {
      color: var(--ink-2);
    }
  }
  .row:hover .tool,
  .row:focus-within .tool,
  .row.menu-open .tool,
  .tool[aria-pressed='true'],
  .tool[aria-expanded='true'],
  .tool.asking {
    opacity: 1;
  }
  .tool:hover,
  .tool[aria-expanded='true'] {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .tool:focus-visible,
  .lock:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
    border-radius: var(--radius-sm);
  }
  .star[aria-pressed='true'] {
    color: var(--akari);
  }
  .star[aria-pressed='true'] :global(svg) {
    fill: currentColor;
  }
  .create.asking {
    color: var(--akari);
    background: color-mix(in oklch, var(--akari) 12%, transparent);
  }
  .create :global(.plus) {
    position: absolute;
    right: 3px;
    bottom: 3px;
    stroke-width: 2;
  }
  @media (prefers-reduced-motion: reduce) {
    .row,
    .lock,
    .tool {
      transition: none;
    }
  }
</style>
