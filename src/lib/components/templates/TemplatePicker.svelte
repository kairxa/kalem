<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { ipc, type TemplateInfo } from '../../ipc';
  import { isBuiltin, templateKey } from '../../codex/kinds';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import { openEntry } from '../codex/open';
  import { fieldLabel } from '../codex/fields';
  import { fieldName } from '../../stores/fields';
  import { project } from '../../stores/project.svelte';
  import { sheetTabbables, trapSheetTab } from '../ui/sheet';

  let { opener: given = null }: { opener?: HTMLElement | null } = $props();

  const uid = $props.id();
  const request = $derived(ui.templatePicker);
  let sheet = $state<HTMLElement | null>(null);
  let list = $state<HTMLElement | null>(null);
  let templates = $state.raw<TemplateInfo[] | null>(null);
  let active = $state(0);
  let loadToken = 0;
  let focusFrame: number | null = null;

  function cancelFocusFrame() {
    if (focusFrame !== null) {
      cancelAnimationFrame(focusFrame);
      focusFrame = null;
    }
  }

  function scheduleFocus(fn: () => void) {
    cancelFocusFrame();
    focusFrame = requestAnimationFrame(() => {
      focusFrame = null;
      fn();
    });
  }

  const NEW: Record<string, MessageKey> = { character: 'codex.newCharacter', place: 'codex.newPlace', item: 'codex.newItem', lore: 'codex.newLore' };
  const KIND: Record<string, MessageKey> = {
    scene: 'template.scene',
    character: 'codex.kind.character',
    place: 'codex.kind.place',
    item: 'codex.kind.item',
    lore: 'codex.kind.lore',
  };

  function label(kind: string, key: string): string {
    if (kind !== 'scene') return fieldLabel(key);
    return fieldName(project.info?.fields.find((f) => f.key === key) ?? { key, name: null });
  }

  function headingTokens(heading: string, kind: string): { kind: 'text' | 'placeholder'; text: string }[] {
    const key: MessageKey = kind === 'scene' ? 'template.placeholder.title' : 'template.placeholder.entryTitle';
    return heading
      .split(/(\{\{title\}\})/g)
      .filter(Boolean)
      .map((part) => (part === '{{title}}' ? { kind: 'placeholder', text: t(key) } : { kind: 'text', text: part }));
  }

  const NONE: TemplateInfo = { id: '', title: '', for: 'character', builtin: false, headings: [], fields: [] };
  const shown = $derived.by(() => {
    const list = (templates ?? []).filter((tpl) => {
      if (!request) return false;
      if (request.for === 'scene') return tpl.for === 'scene';
      if (tpl.for === 'custom' && !codex.def(templateKey(tpl))) return false;
      return tpl.for !== 'scene' && (!request.kind || templateKey(tpl) === request.kind);
    });
    return request?.for === 'entry' && request.pick && templates ? [NONE, ...list] : list;
  });

  function fallback(req: NonNullable<typeof request>): HTMLElement | null {
    if (req.for === 'scene') return document.querySelector(`[data-testid="binder-node"][data-node-id="${CSS.escape(req.parent)}"]`);
    if (req.pick) return document.querySelector('[data-testid="codex-create-template"]');
    return document.querySelector('[data-testid="codex-new"]');
  }

  async function loadTemplates(req: NonNullable<typeof request>, token: number) {
    let all: TemplateInfo[];
    try {
      all = await ipc.templatesList();
    } catch (e) {
      if (token !== loadToken) return;
      templates = [];
      ui.report(e);
      return;
    }
    if (token !== loadToken) return;
    templates = all;
    const idx = req.for === 'entry' && req.selected !== undefined ? shown.findIndex((tpl) => tpl.id === req.selected) : -1;
    active = idx >= 0 ? idx : 0;
    scheduleFocus(() => {
      if (token !== loadToken || !sheet) return;
      (list ?? sheet.querySelector<HTMLElement>('[data-testid="template-picker-close"]') ?? sheet)?.focus();
    });
  }

  $effect(() => {
    const req = request;
    if (!req || !sheet) return;
    const opener = untrack(() => given ?? (document.activeElement as HTMLElement | null));
    const token = ++loadToken;
    untrack(() => {
      templates = null;
      active = 0;
      (sheet?.querySelector<HTMLElement>('[data-testid="template-picker-close"]') ?? sheet)?.focus();
      void loadTemplates(req, token);
    });
    return () => {
      loadToken++;
      cancelFocusFrame();
      const back = opener?.isConnected && opener !== document.body ? opener : fallback(req);
      if (!back) return;
      if (back.closest('[inert]')) {
        void tick().then(() => {
          if (!ui.templatePicker && back.isConnected) back.focus();
        });
      } else {
        back.focus();
      }
    };
  });

  const openScene = $derived.by(() => {
    const id = binder.selectedId;
    const at = id ? binder.find(id) : null;
    return at?.node.kind === 'doc' ? at.node : null;
  });

  async function saveOpen() {
    const scene = openScene;
    if (!scene) return;
    const token = ++loadToken;
    await binder.saveTemplate(scene.id);
    if (token !== loadToken) return;
    try {
      const all = await ipc.templatesList();
      if (token !== loadToken) return;
      templates = all;
    } catch (e) {
      if (token === loadToken) ui.report(e);
      return;
    }
    active = 0;
    scheduleFocus(() => {
      if (token !== loadToken) return;
      list?.focus();
    });
  }

  function close() {
    ui.templatePicker = null;
  }

  async function pick(tpl: TemplateInfo) {
    const req = request;
    close();
    if (!req) return;
    if (req.for === 'scene') {
      await binder.createFromTemplate(req.parent, tpl.id);
      return;
    }
    if (req.pick) return req.pick(tpl.id);
    const kind = templateKey(tpl);
    const id = await codex.create(kind, isBuiltin(kind) ? t(NEW[kind]) : t('codexKind.newOf', { kind: codex.labelFor(kind) }), [], tpl.id);
    if (!id) return;
    codex.renamingId = id;
    void openEntry(id, { focus: false });
  }

  function onListKey(e: KeyboardEvent) {
    const n = shown.length;
    if (!n) return;
    if (e.key === 'ArrowDown') active = Math.min(n - 1, active + 1);
    else if (e.key === 'ArrowUp') active = Math.max(0, active - 1);
    else if (e.key === 'Home') active = 0;
    else if (e.key === 'End') active = n - 1;
    else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      void pick(shown[active]);
      return;
    } else return;
    e.preventDefault();
    list?.querySelector(`#${uid}-o${active}`)?.scrollIntoView?.({ block: 'nearest' });
  }

  function onWindowKey(e: KeyboardEvent) {
    if (!request || e.defaultPrevented || e.isComposing || e.keyCode === 229) return;
    if (sheet?.contains(document.activeElement)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
    } else if (e.key === 'Tab') {
      trapSheetTab(e, sheet, sheetTabbables(sheet));
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key !== 'Tab' || !sheet) return;
    trapSheetTab(e, sheet, sheetTabbables(sheet));
  }
</script>

<svelte:window onkeydown={onWindowKey} />

{#if request}
  <div class="scrim" role="presentation" onclick={close}></div>
  <div class="sheet" role="dialog" data-chrome="sheet" aria-modal="true" aria-labelledby="{uid}-title" tabindex="-1" data-testid="template-picker" bind:this={sheet} {onkeydown}>
    <header class="head">
      <h2 id="{uid}-title">{t(request.for === 'scene' ? 'template.pickScene' : 'template.pickEntry')}</h2>
      <button class="x" title={t('template.close')} aria-label={t('template.close')} data-testid="template-picker-close" onclick={close}>
        <Icon name="close" size={14} />
      </button>
    </header>
    <div class="body-wrap">
      <div class="scroll">
        <div class="scroll-inner">
    {#if templates && !shown.length && request.for === 'scene'}
      <div class="explain" data-testid="template-picker-empty">
        <h3 class="lead">{t('template.explainTitle')}</h3>
        <p class="body">{t('template.explainBody')}</p>
        <h4 class="label-caps">{t('template.usesTitle')}</h4>
        <ul class="uses">
          <li>{t('template.use1')}</li>
          <li>{t('template.use2')}</li>
          <li>{t('template.use3')}</li>
        </ul>
        <h4 class="label-caps">{t('template.stepsTitle')}</h4>
        <ol class="steps">
          <li>{t('template.step1')}</li>
          <li>{t('template.step2')}</li>
          <li>{t('template.step3')}</li>
        </ol>
        {#if openScene}
          <button type="button" class="save" data-testid="template-save-open" onclick={() => void saveOpen()}>{t('template.saveOpen', { title: openScene.title })}</button>
        {/if}
      </div>
    {:else if templates && !shown.length}
      <p class="empty" data-testid="template-picker-empty">{t('template.emptyEntry')}</p>
    {:else if templates}
      <div
        class="list"
        role="listbox"
        tabindex="0"
        aria-label={t('template.list')}
        aria-activedescendant="{uid}-o{active}"
        data-testid="template-list"
        bind:this={list}
        onkeydown={onListKey}
      >
        {#each shown as tpl, i (tpl.id)}
          <!-- svelte-ignore a11y_click_events_have_key_events (the listbox takes the keys) -->
          <div
            class="opt"
            role="option"
            tabindex="-1"
            id="{uid}-o{i}"
            aria-selected={i === active}
            data-testid="template-option"
            data-template-id={tpl.id}
            onpointerenter={() => (active = i)}
            onclick={() => void pick(tpl)}
          >
            {#if tpl === NONE}
              <span class="top"><span class="name">{t('codex.noTemplate')}</span></span>
              <span class="fields">{t('template.noneHint')}</span>
            {:else}
              <span class="top">
                <span class="name">{tpl.title}</span>
                {#if request.for !== 'scene' || tpl.builtin}
                  <span class="kind"
                    >{#if request.for !== 'scene'}{tpl.for === 'custom' ? codex.labelFor(templateKey(tpl)) : t(KIND[tpl.for] ?? 'template.title')}{/if}{#if tpl.builtin}{#if request.for !== 'scene'}<span class="dot" aria-hidden="true"></span>{/if}{t('template.builtin')}{/if}</span
                  >
                {/if}
              </span>
              {#if tpl.headings.length}
                <span class="heads">
                  {#each tpl.headings as h, hi (hi)}{#if hi > 0}<span class="hsep" aria-hidden="true">{' · '}</span>{/if}{#each headingTokens(h, tpl.for) as tok, ti (ti)}{#if tok.kind === 'placeholder'}<span class="ph">{tok.text}</span>{:else}{tok.text}{/if}{/each}{/each}
                </span>
              {/if}
              <span class="fields">{tpl.fields.length ? t('template.fields', { list: tpl.fields.map((key) => label(tpl.for, key)).join(', ') }) : t('template.noFields')}</span>
            {/if}
          </div>
        {/each}
      </div>
      {#if request.for === 'scene'}
        <p class="more" data-testid="template-picker-more">{t('template.moreHint')}</p>
      {/if}
    {/if}
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    background: color-mix(in oklch, var(--bg) 60%, transparent);
    z-index: 40;
    animation: fade 0.24s var(--ease);
  }
  .sheet {
    position: fixed;
    top: var(--titlebar-h);
    right: 0;
    bottom: 0;
    width: min(400px, 100vw);
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    z-index: 41;
    animation: slide 0.32s var(--ease);
    outline: none;
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 22px 12px;
    border-bottom: 1px solid var(--line-soft);
  }
  .head h2 {
    flex: 1;
    min-width: 0;
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    line-height: 1.3;
    letter-spacing: -0.005em;
    color: var(--ink);
    text-wrap: pretty;
  }
  .body-wrap {
    position: relative;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 14px 22px 28px;
    scrollbar-width: thin;
    scrollbar-color: var(--line) transparent;
  }
  .x {
    flex: none;
    width: 28px;
    height: 28px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    transition:
      background-color 0.15s,
      color 0.15s;
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  .x:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .empty {
    margin: 8px 0;
    font-family: var(--serif);
    font-style: italic;
    font-size: 15px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .explain {
    padding: 2px 2px 0;
  }
  .lead {
    margin: 0 0 8px;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 17px;
    line-height: 1.35;
    color: var(--ink);
    text-wrap: balance;
  }
  .body {
    margin: 0 0 22px;
    font-size: 14px;
    line-height: 1.55;
    color: var(--ink-2);
  }
  .explain h4 {
    margin: 0 0 8px;
    font-weight: 400;
  }
  .uses,
  .steps {
    margin: 0 0 22px;
    padding: 0;
    list-style: none;
    font-size: 13.5px;
    line-height: 1.5;
    color: var(--ink-2);
  }
  .uses li,
  .steps li {
    position: relative;
    padding-left: 20px;
    margin-bottom: 5px;
  }
  .uses li::before {
    content: '';
    position: absolute;
    left: 6px;
    top: 0.72em;
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .steps {
    counter-reset: step;
  }
  .steps li {
    counter-increment: step;
  }
  .steps li::before {
    content: counter(step);
    position: absolute;
    left: 2px;
    font-family: var(--serif);
    color: var(--ink-3);
  }
  .save {
    padding: 6px 14px;
    border: 1px solid color-mix(in oklch, var(--akari) 55%, transparent);
    border-radius: var(--radius-btn);
    font-size: 13px;
    line-height: 1.4;
    color: var(--akari);
    text-align: left;
    overflow-wrap: anywhere;
    transition:
      background-color 0.15s,
      color 0.15s,
      border-color 0.15s;
  }
  .save:hover,
  .save:focus-visible {
    background: color-mix(in oklch, var(--akari) 12%, transparent);
    color: var(--ink);
  }
  .save:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .more {
    margin: 14px 10px 0;
    font-size: 12.5px;
    color: var(--ink-3);
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 4px;
    outline: none;
    border-radius: 6px;
  }
  .list:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 4px;
  }
  .opt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 9px 11px;
    border-radius: var(--radius-btn);
    border: 1px solid transparent;
    cursor: pointer;
    transition:
      background-color 0.15s,
      border-color 0.15s;
  }
  .opt:hover {
    background: var(--bg-raise);
  }
  .opt[aria-selected='true'] {
    background: var(--bg-raise);
    border-color: var(--line);
  }
  .list:focus-visible .opt[aria-selected='true'] {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
    background: color-mix(in oklch, var(--akari) 8%, var(--bg-raise));
  }
  .top {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .name {
    flex: 1;
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
  }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--ink-3);
  }
  .dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--ink-3);
  }
  .heads,
  .fields {
    font-size: 13px;
    color: var(--ink-3);
    overflow-wrap: break-word;
  }
  .heads {
    color: var(--ink-2);
  }
  .ph {
    display: inline-block;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: 3px;
    background: var(--bg);
    font-size: 12px;
    line-height: 1.45;
    color: var(--ink-2);
  }
  @keyframes slide {
    from {
      transform: translateX(24px);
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
  }
</style>
