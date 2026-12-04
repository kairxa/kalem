<script lang="ts">
  import { ICONS, ICON_NAMES, ICON_STROKE } from './icons';
</script>

<svg class="sprite" width="0" height="0" aria-hidden="true" data-testid="icon-sprite">
  <defs>
    {#each ICON_NAMES as name (name)}
      <symbol id="i-{name}" viewBox="0 0 16 16">
        <path d={ICONS[name]} stroke-width={ICON_STROKE[name]} />
      </symbol>
    {/each}
  </defs>
</svg>

<style>
  .sprite {
    position: absolute;
    width: 0;
    height: 0;
    overflow: hidden;
  }
</style>
