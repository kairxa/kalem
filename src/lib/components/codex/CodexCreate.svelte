<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { isImeKey } from '../../editor/ime';
  import { t } from '../../i18n';
  import { ipc, type TemplateInfo } from '../../ipc';
  import { codex } from '../../stores/codex.svelte';
  import { isBuiltin, templateKey, type KindKey } from '../../codex/kinds';
  import { ui } from '../../stores/ui.svelte';
  import Icon from '../ui/Icon.svelte';
  import IconTile from '../ui/IconTile.svelte';

  const uid = $props.id();
  const W = 300;

  const req = $derived(ui.codexCreate);
  let box = $state<HTMLElement | null>(null);
  let name = $state('');
  let kind = $state<KindKey>('character');
  let customButton = $state<HTMLButtonElement | null>(null);
  let error = $state<'multiline' | 'blank' | null>(null);
  let templates = $state.raw<TemplateInfo[]>([]);
  let template = $state('');
  let confirmed = $state(false);
  let busy = $state(false);

  const forKind = $derived(templates.filter((x) => templateKey(x) === kind));
  const stem = $derived(kind.startsWith('custom:') ? kind.slice('custom:'.length) : kind);
  const defaultId = $derived(forKind.find((x) => x.id === `templates/${stem}.md` || x.id === `builtin:${kind}`)?.id ?? (isBuiltin(kind) ? (forKind[0]?.id ?? '') : ''));
  const clash = $derived(name.trim() ? codex.clash(name) : null);

  const pos = $derived.by(() => {
    if (!req) return { left: 0, top: 0 };
    const left = Math.max(12, Math.min(req.left - 12, window.innerWidth - W - 12));
    const below = req.bottom + 8;
    return { left, top: below + 260 > window.innerHeight ? Math.max(12, req.top - 268) : below };
  });

  $effect(() => {
    const r = req;
    if (!r) return;
    untrack(() => {
      name = r.name;
      error = r.error;
      kind = 'character';
      confirmed = false;
      busy = false;
      void ipc.templatesList().then(
        (all) => {
          templates = all;
          template = defaultId;
        },
        () => (templates = []),
      );
      void tick().then(() => {
        const input = box?.querySelector<HTMLInputElement>('[data-testid="codex-create-name"]');
        input?.focus();
        input?.select();
      });
    });
  });

  $effect(() => {
    void kind;
    untrack(() => (template = defaultId));
  });

  function close() {
    ui.codexCreate = null;
    editorView()?.focus();
  }

  async function save() {
    const title = name.replace(/\s+/g, ' ').trim();
    if (!title) {
      error = 'blank';
      return;
    }
    if (clash && !confirmed) {
      confirmed = true;
      return;
    }
    if (busy) return;
    busy = true;
    const tpl = template === defaultId ? null : template;
    const id = await codex.create(kind, title, [], tpl);
    busy = false;
    if (id) close();
  }

  function onkeydown(e: KeyboardEvent) {
    if (isImeKey(e)) return;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) {
      e.preventDefault();
      void save();
    } else if (e.key === 'Tab' && box) {
      const stops = [...box.querySelectorAll<HTMLElement>('input:not([type="radio"]), input[type="radio"]:checked, button')].filter((el) => !el.matches(':disabled'));
      const i = stops.indexOf(document.activeElement as HTMLElement);
      e.preventDefault();
      stops[(i + (e.shiftKey ? -1 : 1) + stops.length) % stops.length]?.focus();
    }
  }

  function onpointerdown(e: PointerEvent) {
    if (ui.templatePicker || ui.codexKindSheet) return;
    if (box && !box.contains(e.target as Node)) close();
  }
</script>

<svelte:window onpointerdown={req ? onpointerdown : undefined} />

{#if req}
  <div
    class="pop"
    class:behind={!!ui.templatePicker || !!ui.codexKindSheet}
    inert={!!ui.templatePicker || !!ui.codexKindSheet}
    role="dialog" data-chrome="popover"
    aria-modal="false"
    tabindex="-1"
    aria-labelledby="{uid}-t"
    data-testid="codex-create"
    style:left="{pos.left}px"
    style:top="{pos.top}px"
    style:width="{W}px"
    bind:this={box}
    {onkeydown}
  >
    <h2 id="{uid}-t">{t('codex.create')}</h2>
    <label class="lbl" for="{uid}-name">{t('codex.createName')}</label>
    <input
      id="{uid}-name"
      class="name"
      data-testid="codex-create-name"
      bind:value={name}
      aria-invalid={!!error || undefined}
      aria-describedby={error ? `${uid}-err` : clash ? `${uid}-clash` : undefined}
      oninput={() => {
        error = null;
        confirmed = false;
      }}
    />
    {#if error}
      <p class="error" id="{uid}-err" data-testid="codex-create-error" role="alert">
        {t(error === 'multiline' ? 'codex.createMultiline' : 'codex.createBlank')}
      </p>
    {:else if clash}
      <p class="warn" id="{uid}-clash" data-testid="codex-create-clash" role="status">{t('codex.createClash', { title: clash.title })}</p>
    {/if}
    <fieldset class="kinds" data-testid="codex-create-kind">
      <legend class="lbl">{t('codex.kind')}</legend>
      {#each codex.allKeys() as k (k)}
        {@const tint = isBuiltin(k) ? codex.iconFor(k) : codex.inkFor(k)}
        <label class="pill c-{tint}">
          <input type="radio" name="{uid}-kind" value={k} data-kind={k} bind:group={kind} />
          <IconTile icon={codex.iconFor(k)} {tint} />
          <span>{codex.labelFor(k)}</span>
        </label>
      {/each}
      <button
        class="pill custom"
        type="button"
        data-testid="codex-create-custom"
        aria-haspopup="dialog"
        bind:this={customButton}
        onclick={() => (ui.codexKindSheet = { mode: 'new', opener: customButton, then: (key) => (kind = key) })}>{t('codexKind.custom')}</button
      >
    </fieldset>
    <span class="lbl" id="{uid}-tpl">{t('template.title')}</span>
    <button
      class="tpl"
      data-testid="codex-create-template"
      aria-haspopup="dialog"
      aria-describedby="{uid}-tpl"
      onclick={() => (ui.templatePicker = { for: 'entry', kind, selected: template, pick: (id) => (template = id) })}
    >
      <span>{forKind.find((x) => x.id === template)?.title ?? t('codex.noTemplate')}</span>
      <Icon name="chev" size={10} />
    </button>
    <div class="sheet-actions">
      <button class="btn-cancel" data-testid="codex-create-cancel" onclick={close}>{t('codex.cancel')}</button>
      <button class="btn-action" data-testid="codex-create-save" disabled={busy} onclick={() => void save()}>
        {t(clash && confirmed ? 'codex.createAnyway' : 'codex.createSave')}
      </button>
    </div>
  </div>
{/if}

<style>
  .pop.behind {
    z-index: 39;
    opacity: 0;
    pointer-events: none;
  }
  .pop {
    position: fixed;
    z-index: 45;
    padding: 12px 14px 12px;
    background: var(--bg-raise);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 18px 36px -20px var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: 13px;
    color: var(--ink-2);
    animation: pop-in 0.18s var(--ease);
  }
  h2 {
    margin: 0 0 4px;
    font-size: 12px;
    font-weight: 400;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--kaki);
  }
  :global(:root[data-theme='light']) h2 {
    color: color-mix(in oklch, var(--kaki) 86%, var(--ink));
  }
  .lbl {
    padding: 0;
    font-size: 12px;
    color: var(--ink-3);
  }
  .name {
    padding: 4px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 4px;
    font-family: var(--serif);
    font-size: 16px;
    color: var(--ink);
    outline: none;
  }
  .name:focus {
    border-color: color-mix(in oklch, var(--akari) 60%, transparent);
  }
  .name[aria-invalid='true'] {
    border-color: var(--shu);
  }
  .error,
  .warn {
    margin: 0;
    font-size: 12px;
  }
  .error {
    color: var(--shu);
  }
  .warn {
    color: var(--akari);
  }
  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    border: 0;
    margin: 4px 0 2px;
    padding: 0;
  }
  .kinds legend {
    width: 100%;
    margin-bottom: 4px;
  }
  .pill {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 9px 2px 3px;
    border: 1px solid var(--line-soft);
    border-radius: var(--radius-pill);
    color: var(--ink-2);
    cursor: pointer;
  }
  .pill input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .pill:has(input:checked) {
    color: var(--ink);
    border-color: color-mix(in oklch, var(--c) 60%, transparent);
  }
  .pill.custom {
    padding: 3px 10px;
    font: inherit;
    font-size: inherit;
    border-style: dashed;
    background: transparent;
  }
  .pill.custom:hover {
    color: var(--ink);
  }
  .pill:has(input:focus-visible) {
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 1px;
  }
  .tpl {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 8px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: var(--radius-btn);
    color: var(--ink);
    text-align: left;
  }
  .tpl :global(svg) {
    color: var(--ink-3);
    transform: rotate(90deg);
  }
  .tpl:hover {
    border-color: var(--ink-3);
  }
  .tpl:focus-visible {
    outline: var(--focus-ring-width) solid var(--focus-ring);
  }
  .sheet-actions {
    margin-top: 8px;
  }
  @keyframes pop-in {
    from {
      opacity: 0;
      transform: translateY(-3px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pop {
      animation: none;
    }
  }
</style>
