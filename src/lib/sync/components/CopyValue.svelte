<script lang="ts">
  import './small-button.css';
  import { onDestroy } from 'svelte';
  import { later } from '../../timers';
  import { ts } from '../i18n';

  let { value }: { value: string } = $props();
  let copied = $state(false);
  let cancelStatus: (() => void) | undefined;
  let request = 0;

  $effect(() => {
    void value;
    request++;
    cancelStatus?.();
    cancelStatus = undefined;
    copied = false;
  });

  async function copy(): Promise<void> {
    if (!value) return;
    const current = ++request;
    cancelStatus?.();
    copied = false;
    try {
      await navigator.clipboard.writeText(value);
    } catch {
      return;
    }
    if (current !== request) return;
    copied = true;
    cancelStatus = later('sync.copyStatus', 3000, () => (copied = false));
  }

  onDestroy(() => {
    request++;
    cancelStatus?.();
  });
</script>

<button class="sync-small-button" type="button" aria-disabled={!value} onclick={copy}>{ts('sync.signup.copy')}</button>
<span class="status" role="status">{copied ? ts('sync.signup.copied') : ''}</span>

<style>
  .status {
    order: 1;
    flex-basis: 100%;
    font-size: 12px;
    color: var(--ink-2);
  }
  .status:empty {
    position: absolute;
  }
</style>
