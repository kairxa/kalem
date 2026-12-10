<script lang="ts">
  import { itemLabel, type FormatItem } from '../editor/formatItems';
  import Glyph from '../components/format/Glyph.svelte';
  import Icon from '../components/ui/Icon.svelte';

  let {
    item,
    active,
    enabled,
    onrun,
  }: {
    item: FormatItem;
    active: boolean;
    enabled: boolean;
    onrun: () => void;
  } = $props();
</script>

<button
  type="button"
  class="m-fmt"
  class:shu={item.id === 'comment'}
  class:on={active}
  disabled={!enabled}
  aria-label={itemLabel(item)}
  data-testid="mobile-fmt-{item.id}"
  onpointerdown={(e) => e.preventDefault()}
  onclick={onrun}
>
  {#if item.icon}
    <Icon name={item.icon} size={17} />
  {:else if item.glyph}
    <Glyph name={item.glyph} size={17} />
  {/if}
</button>

<style>
  .m-fmt {
    min-width: 44px;
    min-height: 44px;
    border-radius: var(--radius-lg);
    display: grid;
    place-items: center;
    position: relative;
    color: var(--ink-2);
    flex: none;
    -webkit-tap-highlight-color: transparent;
  }
  .m-fmt.on {
    background: var(--bg-raise);
    color: var(--ink);
  }
  .m-fmt.shu {
    color: var(--shu);
  }
  .m-fmt:disabled {
    opacity: 0.35;
  }
</style>
