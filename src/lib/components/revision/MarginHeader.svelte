<script lang="ts">
  import { t } from '../../i18n';
  import { isMobileOs } from '../../platform';
  import { revision } from '../../stores/revision.svelte';
  import RevisionPill from './RevisionPill.svelte';

  let { scene }: {  scene: boolean } = $props();
</script>

<div class="mtop" data-testid="margin-header" data-revising={revision.status.current !== null ? 'true' : 'false'}>
  <span class="label" data-testid="margin-header-label">{t('margin.header')}</span>
  <RevisionPill {scene} idleLabel={isMobileOs() ? t('mobile.startRevision') : undefined} />
</div>

<style>
  .mtop {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    z-index: 5;
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 12px;
    color: var(--ink-3);
    letter-spacing: 0.02em;
  }
</style>
