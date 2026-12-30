<script lang="ts">
  import { untrack } from 'svelte';
  import { editorView } from '../../editor/codemirror';
  import { createLensExtension, NO_LENS, type LensConfig } from '../../editor/extensions/lens';
  import { imeRebuild, isComposing } from '../../editor/ime';
  import { setLensExtension } from '../../editor/setup';
  import { onViewUpdate } from '../../editor/viewUpdates';
  import { t } from '../../i18n';
  import { codex } from '../../stores/codex.svelte';
  import { craftLenses } from '../../stores/craftLenses.svelte';
  import { editorSession } from '../../stores/editorSession.svelte';
  import { sceneFind } from '../../stores/sceneFind.svelte';
  import { ui } from '../../stores/ui.svelte';

  type EngineMod = typeof import('../../writing/craftLensesEngine');

  let Popover = $state<(typeof import('./LensPopover.svelte'))['default'] | null>(null);
  let engine = $state<EngineMod | null>(null);
  let pendingInstall: (() => void) | null = null;
  let flushScheduled = false;

  function applyOrDefer(fn: () => void): void {
    const view = editorView();
    if (view && isComposing(view)) {
      pendingInstall = fn;
      return;
    }
    pendingInstall = null;
    fn();
  }

  function hasImeRebuildEffect(u: Parameters<Parameters<typeof onViewUpdate>[0]>[0]): boolean {
    for (const tr of u.transactions) {
      for (const ef of tr.effects) {
        if (ef.is(imeRebuild)) return true;
      }
    }
    return false;
  }

  $effect(() => {
    return onViewUpdate((u) => {
      if (!pendingInstall || flushScheduled) return;
      if (!isComposing(u.view) && (hasImeRebuildEffect(u) || !u.view.composing)) {
        flushScheduled = true;
        queueMicrotask(() => {
          flushScheduled = false;
          const v = editorView();
          if (!pendingInstall || (v && isComposing(v))) return;
          const fn = pendingInstall;
          pendingInstall = null;
          fn();
        });
      }
    });
  });

  $effect(() => {
    if (!ui.lensPopoverOpen) return;
    if (!Popover) {
      void import('./LensPopover.svelte')
        .then((m) => {
          Popover = m.default;
        })
        .catch(() => {});
    }
  });

  $effect(() => {
    const active = craftLenses.active;
    const invert = craftLenses.dialogueInvert;
    const words = craftLenses.words;
    const ver = craftLenses.configVersion;
    const proseActive = craftLenses.activeDocIsProse;
    const codexEntries = active === 'repeats' ? codex.entries : [];

    if (!active || !proseActive) {
      untrack(() => {
        applyOrDefer(() => setLensExtension(NO_LENS));
      });
      return;
    }

    if (!engine) {
      void import('../../writing/craftLensesEngine')
        .then((m) => {
          engine = m;
        })
        .catch(() => {});
      return;
    }

    const eng = engine;
    untrack(() => {
      const codexWords = active === 'repeats' ? eng.tokenizeCodexNames(codexEntries) : [];
      const cfg: LensConfig = {
        id: active,
        dialogueInvert: invert,
        words,
        codexWords,
        version: ver,
      };
      const ext = createLensExtension(cfg, eng.scanCraftLens, ({ noDialogue }) => {
        if (active === 'dialogue') craftLenses.setNoDialogue(noDialogue);
      });
      applyOrDefer(() => setLensExtension(ext));
    });
  });

  const chipLabel = $derived.by((): string => {
    if (craftLenses.active === 'dialogue') {
      return craftLenses.dialogueInvert ? t('lenses.narrationOnly') : t('lenses.dialogue');
    }
    if (craftLenses.active === 'repeats') return t('lenses.repeats');
    if (craftLenses.active === 'words') return t('lenses.words');
    return '';
  });
</script>

{#if craftLenses.active && craftLenses.activeDocIsProse && !ui.focus && !sceneFind.open && ui.view === 'write'}
  <div
    class="lens-chip"
    role="status"
    data-testid="active-lens-chip"
  >
    <button
      type="button"
      class="chip-main"
      onclick={() => (ui.lensPopoverOpen = !ui.lensPopoverOpen)}
    >
      {chipLabel}
    </button>
    {#if craftLenses.active === 'dialogue' && !craftLenses.noDialogueHere}
      <button
        type="button"
        class="chip-act"
        data-testid="active-lens-flip"
        onclick={() => craftLenses.toggleDialogueInvert()}
      >
        {t('lenses.flip')}
      </button>
    {/if}
    {#if craftLenses.active === 'dialogue' && craftLenses.noDialogueHere}
      <span class="chip-note" data-testid="active-lens-empty">{t('lenses.noDialogueShort')}</span>
    {/if}
    <button
      type="button"
      class="chip-close"
      aria-label={t('lenses.off')}
      data-testid="active-lens-off"
      onclick={() => {
        craftLenses.clear();
        editorSession.focus();
      }}
    >
      ×
    </button>
  </div>
{/if}

{#if ui.lensPopoverOpen && Popover}
  <Popover onclose={() => (ui.lensPopoverOpen = false)} />
{/if}

<style>
  .lens-chip {
    position: absolute;
    bottom: 14px;
    left: 24px;
    z-index: 16;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 999px;
    padding: 2px 4px 2px 10px;
    box-shadow: 0 6px 18px -12px var(--shadow);
    font-size: 12px;
    color: var(--ink-2);
  }
  .chip-main,
  .chip-act,
  .chip-close {
    border: 0;
    background: transparent;
    color: inherit;
    font-size: 12px;
    cursor: pointer;
    padding: 3px 6px;
    border-radius: 999px;
  }
  .chip-main {
    color: var(--ink);
    font-weight: 500;
  }
  .chip-act:hover,
  .chip-close:hover,
  .chip-main:hover {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .chip-note {
    font-size: 12px;
    color: var(--ink-3);
    padding: 0 4px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .lens-chip {
    top: calc(12px + var(--safe-top, 0px));
    right: calc(12px + var(--safe-right, 0px));
    bottom: auto;
    left: auto;
    min-height: 44px;
  }
  :global(:is([data-platform='android'], [data-platform='ios'])) .chip-main,
  :global(:is([data-platform='android'], [data-platform='ios'])) .chip-act,
  :global(:is([data-platform='android'], [data-platform='ios'])) .chip-close {
    min-height: 44px;
    min-width: 44px;
  }
</style>
