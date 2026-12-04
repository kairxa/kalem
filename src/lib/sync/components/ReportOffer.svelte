<script lang="ts">
  import { t } from '../../i18n';
  import { ui } from '../../stores/ui.svelte';
  import { returnToReportOffer } from '../focus';

  let { target, description, class: actionClass }: { target: string; description: string; class: string } = $props();

  function open(): void {
    const offer = target;
    ui.settingsOpen = false;
    ui.openReport(null, () => {
      ui.openSettings?.('sync');
      if (ui.settingsOpen && ui.settingsPage === 'sync') returnToReportOffer(offer);
    });
  }
</script>

<button type="button" id={target} class={actionClass} data-testid="sync-report-offer" aria-haspopup="dialog"
  aria-describedby={description} onclick={open}>{t('report.open')}</button>
