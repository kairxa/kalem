<script lang="ts">
  import { onMount, type Component } from 'svelte';
  import { bubbleGroups, formatItems } from '../editor/formatItems';
  import { onViewUpdate } from '../editor/viewUpdates';
  import { codex } from '../stores/codex.svelte';
  import { editorSession } from '../stores/editorSession.svelte';
  import { project } from '../stores/project.svelte';
  import { activeRoom, type Room } from '../stores/spine';
  import { stats } from '../stores/stats.svelte';
  import { timeline } from '../stores/timeline.svelte';
  import { ui } from '../stores/ui.svelte';
  import { mobile } from './hooks.svelte';
  import MobileFormatBar from './MobileFormatBar.svelte';
  import MobileLandscapeRail from './MobileLandscapeRail.svelte';
  import MobilePortraitBar from './MobilePortraitBar.svelte';
  import MobileReanchorBar from './MobileReanchorBar.svelte';
  import { observeDuoRail } from './spineFormat';

  let {
    syncPill = null,
    onfocus,
    onroom,
  }: {
    syncPill?: Component | null;
    onfocus: () => void;
    onroom: (room: Room) => void;
  } = $props();

  const progressPct = $derived(Math.min(100, Math.round((stats.sessionProgress ?? 0) * 100)));
  const turned = $derived(mobile.hasSelection && ui.view === 'write' && !mobile.contentsOpen && !mobile.marginOpen && !mobile.commentComposer && !mobile.codexCard);
  const isLand = $derived(mobile.form === 'phone-land');
  const isTablet = $derived(mobile.form === 'tablet');
  const codexDesk = $derived(ui.view === 'write' && codex.isEntry(editorSession.activeId));
  const room = $derived(activeRoom({ view: ui.view, codexDesk }));
  const marginDisabled = $derived(ui.view === 'write' && !editorSession.activeId);
  const timelineDetailOnly = $derived(
    mobile.form === 'phone' && ui.view === 'timeline' && ui.timelineSheet && !timeline.sheet && ui.viewModalCount === 1,
  );
  const spineInert = $derived(!!mobile.commentComposer || !!mobile.codexCard || (ui.hasViewModal && !(timelineDetailOnly && !isLand)));
  const sheetOpen = $derived(mobile.contentsOpen || (mobile.marginOpen && !mobile.marginDocked));
  const reanchoringDraft = $derived(mobile.getDraftById(mobile.reanchoringDraftId));
  let duoRail = $state(false);
  let duoRailTop = $state(174);
  const duoKbBar = $derived(duoRail && mobile.form === 'phone' && mobile.kbOpen);
  const duoKbTight = $derived(duoKbBar && mobile.viewportHeight > 0 && mobile.viewportHeight - mobile.kbPx - (duoRailTop + 6) < 156);
  let formatTick = $state(0);

  $effect(() => {
    if (!turned && mobile.formatMoreOpen) {
      mobile.formatMoreOpen = false;
    }
  });

  onMount(() => {
    const offDuo = observeDuoRail((on, top) => {
      duoRail = on;
      duoRailTop = top;
    });
    const offView = onViewUpdate((u) => {
      if (turned && (u.docChanged || u.selectionSet)) formatTick += 1;
    });
    return () => {
      offDuo();
      offView();
    };
  });

  const allItems = $derived(turned ? bubbleGroups().flat().filter((item) => item.group !== 'extension') : []);
  const thesaurusItem = $derived(turned ? formatItems().find((item) => item.id === 'thesaurus') : undefined);
  const landItems = $derived(thesaurusItem ? [...allItems, thesaurusItem] : allItems);

  function toggleMargin(): void {
    if (marginDisabled) return;
    if (ui.view === 'timeline') {
      if (ui.hasViewModal && !timelineDetailOnly) return;
      ui.timelineSheet = !ui.timelineSheet;
      return;
    }
    if (ui.hasViewModal) return;
    if (mobile.marginOpen) mobile.closeMargin();
    else mobile.openMargin();
  }
</script>

{#if project.info}
  {#if reanchoringDraft && ui.view === 'write' && !mobile.commentComposer && !mobile.contentsOpen && !mobile.marginOpen}
    <MobileReanchorBar
      kind={reanchoringDraft.kind}
      {isLand}
      {isTablet}
      oncancel={() => (mobile.reanchoringDraftId = null)}
    />
  {/if}
  {#if isLand}
    <MobileLandscapeRail
      {syncPill}
      {room}
      {spineInert}
      {sheetOpen}
      {turned}
      {landItems}
      {formatTick}
      {progressPct}
      {marginDisabled}
      {onfocus}
      {onroom}
      ontick={() => (formatTick += 1)}
    />
  {:else if turned}
    <MobileFormatBar {allItems} {thesaurusItem} {formatTick} ontick={() => (formatTick += 1)} />
  {:else}
    <MobilePortraitBar
      {syncPill}
      {room}
      {isTablet}
      {spineInert}
      {sheetOpen}
      {timelineDetailOnly}
      {duoKbBar}
      {duoKbTight}
      {progressPct}
      {marginDisabled}
      {onfocus}
      {onroom}
      ontoggleMargin={toggleMargin}
    />
  {/if}
{/if}
