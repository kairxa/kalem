<script lang="ts">
  import { tp } from '../i18n';
  import { publishStore } from '../store.svelte';

  let { onclose }: { onclose: () => void } = $props();

  function openStudio() {
    onclose();
    if (publishStore.signedIn) {
      void publishStore.openStudio();
    } else {
      publishStore.openSheet();
    }
  }
</script>

<button type="button" role="menuitem" data-testid="storyboard-studio-btn" onclick={openStudio}>
  {tp('publish.storyboard.openStudio')}
</button>
