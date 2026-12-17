<script lang="ts">
  import { t } from '../../../i18n';
  import type { BinderNode, PlotStructure, PlotlineDef } from '../../../ipc';
  import type { BeatPlace } from '../../../plot/beats';
  import type { Dye } from '../../../plot/dyes';
  import type { GridModel } from '../../../plot/grid';
  import Icon from '../../ui/Icon.svelte';
  import { sheetKeys, viewModal } from '../../ui/sheet';
  import Inspector from '../margin/Inspector.svelte';
  import Margin from '../margin/Margin.svelte';

  let {
    model,
    structure,
    places,
    plotlines,
    dyes,
    starts,
    selected,
    armed,
    emptyChapter,
    pacingOpen,
    chapterOf,
    onclosepacing,
    onjump,
    onarm,
    onclearbeat,
    onopen,
    onstructure,
    ondismissinspector,
  }: {
    model: GridModel | null;
    structure: PlotStructure | null;
    places: BeatPlace[];
    plotlines: readonly PlotlineDef[];
    dyes: ReadonlyMap<string, Dye>;
    starts: ReadonlyMap<string, number>;
    selected: BinderNode | null;
    armed: string | null;
    emptyChapter: string | null;
    pacingOpen: boolean;
    chapterOf: (id: string) => string;
    onclosepacing: () => void;
    onjump: (id: string) => void;
    onarm: (beat: string) => void;
    onclearbeat: (id: string) => void;
    onopen: (id: string) => void;
    onstructure: () => void;
    ondismissinspector: (openAfter?: string) => void;
  } = $props();

  let pacingSheet = $state<HTMLElement | null>(null);
  let inspectorSheet = $state<HTMLElement | null>(null);
  let inspectorRef = $state<{ flush: () => Promise<boolean> }>();
  let dismissingInspector = false;

  async function dismissInspector(openAfter?: string): Promise<void> {
    if (dismissingInspector) return;
    dismissingInspector = true;
    try {
      const ok = inspectorRef ? await inspectorRef.flush() : true;
      if (!ok) return;
      ondismissinspector(openAfter);
    } finally {
      dismissingInspector = false;
    }
  }

  $effect(() => {
    if (pacingOpen && pacingSheet) {
      pacingSheet.querySelector<HTMLElement>('[data-testid="plot-phone-sheet-close"]')?.focus({ preventScroll: true });
    }
  });

  $effect(() => {
    if (selected && inspectorSheet) {
      inspectorSheet.querySelector<HTMLElement>('[data-testid="plot-inspector-close"]')?.focus({ preventScroll: true });
    }
  });
</script>

{#if pacingOpen && !selected && model}
  <div class="p-scrim" role="presentation" onclick={onclosepacing}></div>
  <div
    class="p-sheet"
    role="dialog"
    aria-modal="true"
    aria-label={t('plot.phone.pacing')}
    tabindex="-1"
    data-testid="plot-phone-pacing-sheet"
    bind:this={pacingSheet}
    {@attach viewModal}
    onkeydown={(e) => sheetKeys(e, pacingSheet, onclosepacing)}
  >
    <div class="p-sheet-head">
      <span class="p-sheet-title">{t('plot.phone.pacing')}</span>
      <button
        type="button"
        class="p-sheet-close"
        data-testid="plot-phone-sheet-close"
        aria-label={t('mobile.closeSheet')}
        onclick={onclosepacing}
      >
        <Icon name="close" size={16} />
      </button>
    </div>
    <div class="p-sheet-body">
      <Margin
        {model}
        {structure}
        {places}
        {plotlines}
        {dyes}
        selected={null}
        {chapterOf}
        {starts}
        {armed}
        litBeat={null}
        {emptyChapter}
        {onjump}
        {onarm}
        {onclearbeat}
        onlightbeat={() => {}}
        ondragbeat={() => {}}
        {onopen}
        onclose={onclosepacing}
        {onstructure}
      />
    </div>
  </div>
{/if}

{#if selected}
  <div class="p-scrim" role="presentation" onclick={() => void dismissInspector()}></div>
  <div
    class="p-sheet"
    role="dialog"
    aria-modal="true"
    aria-label={t('plot.inspector.heading')}
    tabindex="-1"
    data-testid="plot-phone-inspector-sheet"
    bind:this={inspectorSheet}
    {@attach viewModal}
    onkeydown={(e) => sheetKeys(e, inspectorSheet, () => void dismissInspector())}
  >
    <div class="p-sheet-body p-ins-body">
      <Inspector
        bind:this={inspectorRef}
        node={selected}
        chapter={chapterOf(selected.id)}
        start={starts.get(selected.id) ?? null}
        {structure}
        {plotlines}
        {dyes}
        onopen={() => void dismissInspector(selected.id)}
        onclose={() => void dismissInspector()}
      />
    </div>
  </div>
{/if}

<style>
  .p-scrim {
    position: fixed;
    inset: 0 0 calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px)) 0;
    z-index: 60;
    background: color-mix(in oklab, var(--bg) 55%, transparent);
    animation: p-scrim-in 0.18s var(--ease);
  }
  :global(html[data-mobile-form='phone-land']) .p-scrim {
    inset: 0;
  }
  .p-sheet {
    position: fixed;
    left: var(--safe-left, 0px);
    right: var(--safe-right, 0px);
    bottom: calc(var(--mobile-spine-h, 56px) + var(--safe-bottom-eff, 0px) + var(--kb, 0px));
    z-index: 61;
    max-height: min(76dvh, calc(100dvh - var(--mobile-spine-h, 56px) - var(--safe-bottom-eff, 0px) - var(--safe-top, 0px) - var(--kb, 0px) - 20px));
    display: flex;
    flex-direction: column;
    background: var(--bg-drawer);
    border-top: 1px solid var(--line);
    border-radius: var(--radius-sheet) var(--radius-sheet) 0 0;
    box-shadow: 0 -18px 36px -24px var(--shadow);
    overflow: hidden;
    animation: p-sheet-up 0.24s var(--ease);
  }
  .p-sheet-head {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 4px 6px 4px 16px;
    border-bottom: 1px solid var(--line-soft);
  }
  .p-sheet-title {
    font-family: var(--serif);
    font-size: 17px;
    color: var(--ink);
  }
  .p-sheet-close {
    width: 44px;
    height: 44px;
    min-width: 44px;
    min-height: 44px;
    display: grid;
    place-items: center;
    color: var(--ink-2);
  }
  .p-sheet-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
  }
  .p-ins-body {
    padding: 14px 16px 24px;
  }
  .p-sheet-body :global([data-testid='plot-margin']) {
    border: 0;
    padding: 12px 16px 24px;
  }
  @keyframes p-scrim-in {
    from { opacity: 0; }
  }
  @keyframes p-sheet-up {
    from { opacity: 0; transform: translateY(24px); }
  }
  @media (prefers-reduced-motion: reduce) {
    .p-scrim,
    .p-sheet {
      animation: none;
      transition: none;
    }
  }
</style>
