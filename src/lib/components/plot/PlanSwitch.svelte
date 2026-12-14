<script lang="ts">
  import { t } from '../../i18n';
  import { planProgress } from '../../plan/progress';
  import { binder } from '../../stores/binder.svelte';
  import { codex } from '../../stores/codex.svelte';
  import { project } from '../../stores/project.svelte';
  import { formatNumber } from '../../stores/stats.svelte';
  import { ui } from '../../stores/ui.svelte';
  import RoomSwitch, { type RoomSwitchOption } from '../ui/RoomSwitch.svelte';

  let {
    room,
    onswitch,
    ontimeline,
  }: {
    room: 'grid' | 'plan' | 'timeline';
    onswitch?: () => void;
    ontimeline?: () => void;
  } = $props();

  const progress = $derived(planProgress(binder.tree, project.info, codex.entries));
  const done = $derived(progress.filter((p) => p.state === 'done').length);
  const count = $derived(`${formatNumber(done)}/${formatNumber(progress.length)}`);
  const said = $derived(t('plan.switchDone', { done: formatNumber(done), total: formatNumber(progress.length) }));

  function goGrid() {
    if (room === 'plan' && onswitch) return onswitch();
    ui.plotSub = 'plot';
    ui.view = 'plot';
    ui.plotShowSeq++;
  }

  function goPlan() {
    if (room === 'grid' && onswitch) return onswitch();
    ui.plotSub = 'plan';
    ui.view = 'plan';
  }

  function goTimeline() {
    if (ontimeline) return ontimeline();
    ui.openTimeline();
  }

  const options = $derived<RoomSwitchOption[]>([
    {
      id: 'grid',
      label: t('plan.switchGrid'),
      active: room === 'grid',
      testid: room === 'grid' ? 'plot-grid-current' : 'plan-close',
      tip: room === 'grid' ? undefined : t('plan.closeHint'),
      run: goGrid,
    },
    {
      id: 'plan',
      label: t('plan.open'),
      active: room === 'plan',
      testid: 'plot-plan',
      tip: room === 'plan' ? undefined : t('plan.openHint'),
      badge: count,
      badgeAria: said,
      run: goPlan,
    },
    {
      id: 'timeline',
      label: t('timeline.title'),
      active: room === 'timeline',
      testid: 'plot-timeline',
      tip: room === 'timeline' ? undefined : t('timeline.open'),
      run: goTimeline,
    },
  ]);
</script>

<RoomSwitch label={t('plan.switch')} testid="plan-switch" {room} {options} />
