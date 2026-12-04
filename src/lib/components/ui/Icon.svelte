<script lang="ts" module>
  export { ICONS, type IconName } from './icons';
</script>

<script lang="ts">
  import type { IconName } from './icons';

  let { name, size = 14, class: cls = '' }: { name: IconName; size?: number; class?: string } = $props();
</script>

<svg class="g {cls}" width={size} height={size} aria-hidden="true" data-icon={name}>
  <use href="#i-{name}" />
</svg>

<style>
  .g {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.35;
    stroke-linecap: round;
    stroke-linejoin: round;
    flex: none;
  }
</style>
