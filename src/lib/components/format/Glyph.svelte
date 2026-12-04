<script lang="ts">
  import { GLYPHS, type GlyphName } from './glyphs';

  let { name, size = 14 }: { name: GlyphName; size?: number } = $props();
</script>

<svg class="glyph" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true" data-glyph={name}><path d={GLYPHS[name]} /></svg>

<style>
  .glyph {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.35;
    stroke-linecap: round;
    stroke-linejoin: round;
    flex: none;
  }
</style>
