<script lang="ts">
  import { t } from '../../i18n';
  import type { BinderNode } from '../../ipc';
  import { docsIn } from '../../stores/board';
  import { isMobileOs } from '../../platform';
  import { formatCount, stats } from '../../stores/stats.svelte';
  import Icon from '../ui/Icon.svelte';
  import { scenesText } from './text';

  let {
    node,
    focusable = false,
    onkey,
    onopen,
    onfocus,
  }: { node: BinderNode; focusable?: boolean; onkey: (e: KeyboardEvent) => void; onopen: () => void; onfocus: () => void } = $props();

  const uid = $props.id();
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions (a roving-tabindex card grid; keys are handled by the corkboard) -->
<div
  class="folder"
  role="listitem"
  tabindex={focusable ? 0 : -1}
  aria-labelledby="{uid}-t"
  data-testid="folder-card"
  data-node-id={node.id}
  data-sortable-id={node.id}
  data-flip-id={node.id}
  data-no-drag
  onkeydown={onkey}
  onclick={() => {
    if (isMobileOs()) onopen();
  }}
  ondblclick={onopen}
  onfocus={(e) => {
    if (e.target === e.currentTarget) onfocus();
  }}
>
  <div class="top"><Icon name="folder" size={14} /><span>{t('board.folder')}</span></div>
  <h3 id="{uid}-t">{node.title}</h3>
  <div class="rule" aria-hidden="true"></div>
  <p class="tot">{scenesText(docsIn(node).length)} · {formatCount(stats.pick(node.counts), stats.unit)}</p>
  <p class="hint"><span>{t('board.folderHint')}</span><Icon name="chev" size={11} /></p>
</div>

<style>
  .folder {
    position: relative;
    background: color-mix(in oklch, var(--kuchiba) 5%, var(--bg-raise));
    border: 1px solid color-mix(in oklch, var(--kuchiba) 32%, var(--line));
    border-radius: 3px;
    padding: 16px 20px 14px;
    min-height: 168px;
    display: flex;
    flex-direction: column;
    cursor: pointer;
    outline: none;
    color: var(--ink-3);
    box-shadow:
      inset 0 2px 0 color-mix(in oklch, var(--kuchiba) 42%, transparent),
      0 1px 1px color-mix(in oklch, var(--shadow) 35%, transparent),
      0 5px 0 -2px var(--bg-drawer),
      0 5px 0 -1px color-mix(in oklch, var(--kuchiba) 26%, var(--line)),
      0 12px 24px -16px color-mix(in oklch, var(--shadow) 82%, transparent);
    transition:
      transform 0.24s var(--ease),
      border-color 0.24s,
      background-color 0.24s,
      box-shadow 0.24s var(--ease);
  }
  .folder:hover {
    transform: translateY(-2px);
    background: color-mix(in oklch, var(--kuchiba) 8%, var(--bg-hover));
    border-color: color-mix(in oklch, var(--kuchiba) 55%, var(--line));
    box-shadow:
      inset 0 2px 0 color-mix(in oklch, var(--kuchiba) 62%, transparent),
      0 2px 2px color-mix(in oklch, var(--shadow) 30%, transparent),
      0 6px 0 -2px var(--bg-drawer),
      0 6px 0 -1px color-mix(in oklch, var(--kuchiba) 38%, var(--line)),
      0 20px 32px -18px color-mix(in oklch, var(--shadow) 88%, transparent);
  }
  .folder:focus-visible {
    border-color: color-mix(in oklch, var(--akari) 75%, transparent);
    outline: var(--focus-ring-width) solid var(--focus-ring);
    outline-offset: 2px;
  }
  :global(html[data-theme='light']) .folder {
    background: color-mix(in oklch, var(--kuchiba) 6%, color-mix(in oklch, var(--bg) 56%, white));
    border-color: color-mix(in oklch, var(--kuchiba) 38%, var(--line));
    box-shadow:
      inset 0 2px 0 color-mix(in oklch, var(--kuchiba) 46%, transparent),
      0 1px 2px color-mix(in oklch, var(--shadow) 20%, transparent),
      0 5px 0 -2px color-mix(in oklch, var(--bg) 72%, white),
      0 5px 0 -1px color-mix(in oklch, var(--kuchiba) 30%, var(--line)),
      0 12px 22px -18px color-mix(in oklch, var(--shadow) 42%, transparent);
  }
  :global(html[data-theme='light']) .folder:hover {
    background: color-mix(in oklch, var(--kuchiba) 9%, color-mix(in oklch, var(--bg) 34%, white));
    border-color: color-mix(in oklch, var(--kuchiba) 58%, var(--line));
  }
  .top {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--kuchiba);
  }
  h3 {
    font-family: var(--serif);
    font-weight: 400;
    font-size: 20px;
    line-height: 1.25;
    margin: 9px 0 10px;
    color: var(--ink);
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .rule {
    height: 1px;
    background: color-mix(in oklch, var(--kuchiba) 50%, transparent);
    margin: 0 -20px 12px;
  }
  p {
    margin: 0;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .hint {
    margin-top: auto;
    padding-top: 18px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    font-size: 12px;
    color: var(--ink-2);
    white-space: nowrap;
  }
  @media (prefers-reduced-motion: reduce) {
    .folder {
      transition: none;
    }
    .folder:hover {
      transform: none;
    }
  }
</style>
