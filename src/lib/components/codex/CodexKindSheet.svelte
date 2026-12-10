<script lang="ts">
  import { untrack } from 'svelte';
  import { t, type MessageKey } from '../../i18n';
  import { ipc, type Ink } from '../../ipc';
  import { cleanName, freeInk, isBuiltin, KIND_INKS, nameProblem, pairOf, type KindKey } from '../../codex/kinds';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { project } from '../../stores/project.svelte';
  import { ui, type CodexKindSheetRequest } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import Select from '../ui/Select.svelte';

  let { request }: { request: CodexKindSheetRequest } = $props();

  const uid = $props.id();
  let sheet = $state<HTMLElement | null>(null);
  let nameEl = $state<HTMLInputElement | null>(null);
  const key = $derived(request.id ? `custom:${request.id}` : null);
  const def = $derived(key ? codex.def(key) : null);
  // svelte-ignore state_referenced_locally (filled once, as the sheet opens)
  let name = $state(request.mode === 'rename' ? (codex.def(`custom:${request.id}`)?.name ?? '') : '');
  // svelte-ignore state_referenced_locally
  let color = $state<Ink>(request.mode === 'rename' ? (codex.def(`custom:${request.id}`)?.color ?? 'nezumi') : freeInk(codex.kinds));
  let tried = $state(false);
  let busy = $state(false);

  const others = $derived(codex.kinds.filter((k) => k.id !== request.id));
  const problem = $derived(nameProblem(name, others));
  const PROBLEM: Record<string, MessageKey> = { blank: 'codexKind.nameBlank', long: 'codexKind.nameLong', taken: 'codexKind.nameTaken' };

  const live = $derived(key ? codex.ofKind(key).length : 0);
  const trashed = $derived(request.id ? (binder.tree?.trash ?? []).filter((n) => n.trashed_from === `codex-custom-${request.id}`).length : 0);
  const targets = $derived(codex.allKeys().filter((k) => k !== key && (isBuiltin(k) || codex.def(k))));
  let moveTo = $state<KindKey>('character');
  let templates = $state(0);
  $effect(() => {
    if (request.mode !== 'delete' || !request.id) return;
    const id = request.id;
    void ipc.templatesList().then(
      (list) => (templates = list.filter((x) => x.custom_kind === id).length),
      () => (templates = 0),
    );
  });

  $effect(() => {
    if (!sheet) return;
    const opener = untrack(() => request.opener);
    requestAnimationFrame(() => (nameEl ?? sheet?.querySelector<HTMLElement>('[data-testid="codex-kind-move-to"], [data-testid="codex-kind-delete-confirm"]'))?.focus());
    return () => {
      const back = opener?.isConnected ? opener : document.querySelector<HTMLElement>('[data-testid="codex-new"]');
      back?.focus();
    };
  });

  function close() {
    ui.codexKindSheet = null;
  }

  async function save() {
    tried = true;
    if (problem || busy) return;
    busy = true;
    try {
      if (request.mode === 'new') {
        const made = await project.createKind(cleanName(name), color);
        if (!made) return;
        const then = request.then;
        close();
        then?.(made);
      } else if (request.id && (await project.setKind(request.id, { name: cleanName(name), color }))) close();
    } finally {
      busy = false;
    }
  }

  async function remove() {
    if (!request.id || busy) return;
    busy = true;
    try {
      const pair = live || trashed ? pairOf(moveTo) : null;
      if (await project.deleteKind(request.id, pair)) close();
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
      return;
    }
    if (e.key !== 'Tab' || !sheet) return;
    const stops = [...sheet.querySelectorAll<HTMLElement>('button:not(:disabled), input:not([type="radio"]), input[type="radio"]:checked')];
    if (!stops.length) return;
    const i = stops.indexOf(document.activeElement as HTMLElement);
    e.preventDefault();
    stops[(i + (e.shiftKey ? -1 : 1) + stops.length) % stops.length].focus();
  }

  const title = $derived(
    request.mode === 'new'
      ? t('codexKind.newTitle')
      : request.mode === 'rename'
        ? t('codexKind.renameTitle', { kind: def?.name ?? request.id ?? '' })
        : t('codexKind.deleteTitle', { kind: def?.name ?? request.id ?? '' }),
  );
</script>

<div class="scrim" role="presentation" onclick={close}></div>
<div class="sheet" role="dialog" data-chrome="sheet" aria-modal="true" aria-labelledby="{uid}-title" tabindex="-1" data-testid="codex-kind-sheet" data-mode={request.mode} bind:this={sheet} {onkeydown}>
  <header class="head">
    <h2 id="{uid}-title">{title}</h2>
    <button class="x" title={t('codexKind.cancel')} aria-label={t('codexKind.cancel')} data-testid="codex-kind-close" onclick={close}>
      <Icon name="close" size={14} />
    </button>
  </header>

  {#if request.mode === 'delete'}
    {#if !live && !trashed}
      <p class="lead">{t('codexKind.deleteEmpty', { kind: def?.name ?? request.id ?? '' })}</p>
      {#if templates}
        <p class="note" data-testid="codex-kind-delete-templates">{t('codexKind.deleteTemplates')}</p>
      {/if}
      <div class="sheet-actions">
        <button class="btn-cancel" onclick={close}>{t('codexKind.cancel')}</button>
        <button class="btn-action danger" data-testid="codex-kind-delete-confirm" disabled={busy} onclick={() => void remove()}>{t('codexKind.deleteConfirm')}</button>
      </div>
    {:else}
      <p class="lead" id="{uid}-to">
        {live + trashed === 1
          ? t('codexKind.deleteMove1', { kind: def?.name ?? request.id ?? '' })
          : t('codexKind.deleteMove', { kind: def?.name ?? request.id ?? '', n: formatNumber(live + trashed) })}
      </p>
      <Select testid="codex-kind-move-to" labelledby="{uid}-to" value={moveTo} options={targets.map((k) => ({ value: k, label: codex.labelFor(k) }))} onchange={(v) => (moveTo = v)} />
      {#if trashed}
        <p class="note">{t('codexKind.inTrash', { n: formatNumber(trashed) })}</p>
      {/if}
      <div class="sheet-actions">
        <button class="btn-cancel" onclick={close}>{t('codexKind.cancel')}</button>
        <button class="btn-action danger" data-testid="codex-kind-delete-confirm" disabled={busy} onclick={() => void remove()}>{t('codexKind.moveAndDelete')}</button>
      </div>
    {/if}
  {:else}
    <form
      onsubmit={(e) => {
        e.preventDefault();
        void save();
      }}
    >
      <label class="label-caps" for="{uid}-name">{t('codexKind.name')}</label>
      <input
        id="{uid}-name"
        class="name"
        data-testid="codex-kind-name"
        bind:this={nameEl}
        bind:value={name}
        placeholder={t('codexKind.namePlaceholder')}
        autocomplete="off"
        spellcheck="false"
        maxlength="80"
        aria-invalid={tried && problem ? 'true' : undefined}
        aria-describedby={tried && problem ? `${uid}-err` : undefined}
      />
      {#if tried && problem}
        <p class="err" id="{uid}-err" data-testid="codex-kind-name-error" role="alert">{t(PROBLEM[problem], { name: cleanName(name) })}</p>
      {/if}
      <fieldset class="inks" data-testid="codex-kind-ink">
        <legend class="label-caps">{t('codexKind.colour')}</legend>
        <div class="swatches">
          {#each KIND_INKS as ink (ink)}
            <label class="sw c-{ink}" title={t(`ink.${ink}` as MessageKey)}>
              <input type="radio" name="{uid}-ink" value={ink} data-ink={ink} aria-label={t(`ink.${ink}` as MessageKey)} checked={color === ink} onchange={() => (color = ink)} />
              <i aria-hidden="true"></i>
            </label>
          {/each}
        </div>
      </fieldset>
      <div class="sheet-actions">
        <button type="button" class="btn-cancel" onclick={close}>{t('codexKind.cancel')}</button>
        <button type="submit" class="btn-action" data-testid="codex-kind-save" disabled={busy}>{t(request.mode === 'new' ? 'codexKind.make' : 'codexKind.save')}</button>
      </div>
    </form>
  {/if}
</div>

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
    width: min(380px, 100vw);
    overflow-y: auto;
    background: var(--bg-drawer);
    border-left: 1px solid var(--line-soft);
    box-shadow: -12px 0 32px -24px var(--shadow);
    padding: 12px 22px 32px;
    z-index: 41;
    animation: slide 0.32s var(--ease);
    scrollbar-width: thin;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    padding: 4px 0 14px;
    border-bottom: 1px solid var(--line-soft);
    margin-bottom: 16px;
  }
  .head h2 {
    margin: 0;
    font-family: var(--serif);
    font-weight: 400;
    font-size: 21px;
    letter-spacing: -0.005em;
    color: var(--ink);
  }
  .x {
    width: 28px;
    height: 28px;
    border-radius: var(--radius-btn);
    display: grid;
    place-items: center;
    color: var(--ink-3);
    align-self: center;
  }
  .x:hover {
    background: var(--bg-raise);
    color: var(--ink-2);
  }
  form {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .name {
    height: 34px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 14px;
  }
  .name:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .err {
    margin: 0;
    font-size: 12px;
    color: var(--shu);
  }
  .inks {
    border: 0;
    margin: 10px 0 0;
    padding: 0;
  }
  .inks legend {
    margin-bottom: 8px;
    padding: 0;
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  .sw {
    position: relative;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    cursor: pointer;
  }
  .sw input {
    position: absolute;
    inset: 0;
    opacity: 0;
    margin: 0;
    cursor: pointer;
  }
  .sw i {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--c);
  }
  .sw:has(input:checked) {
    box-shadow: 0 0 0 1.5px var(--c);
  }
  .sw:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  .lead {
    display: block;
    margin: 0 0 12px;
    font-family: var(--serif);
    font-size: 16px;
    line-height: 1.45;
    color: var(--ink);
  }
  .note {
    margin: 8px 0 0;
    font-size: 13px;
    color: var(--ink-3);
  }
  .sheet-actions {
    margin-top: 18px;
  }
  @media (prefers-reduced-motion: reduce) {
    .scrim,
    .sheet {
      animation: none;
    }
  }
</style>
