import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { clearMocks } from '@tauri-apps/api/mocks';
import '../../../test/dom';
import { TestBackend } from '../../../test/mock-adapter';
import { setLocale } from '../../../i18n';
import { binder } from '../../../stores/binder.svelte';
import { editorSession } from '../../../stores/editorSession.svelte';
import { project } from '../../../stores/project.svelte';
import { timeline } from '../../../stores/timeline.svelte';
import { ui } from '../../../stores/ui.svelte';
import Inspector from './Inspector.svelte';

let backend: TestBackend;
const settle = async () => {
  for (let i = 0; i < 20; i++) await Promise.resolve();
  await tick();
};

beforeEach(async () => {
  setLocale('en');
  vi.spyOn(console, 'debug').mockImplementation(() => {});
  vi.spyOn(console, 'warn').mockImplementation(() => {});
  backend = new TestBackend().install();
  ui.reset();
  timeline.reset();
  await project.open('/home/me/lantern');
});

afterEach(() => {
  cleanup();
  timeline.reset();
  editorSession.reset();
  binder.reset();
  project.info = null;
  clearMocks();
  vi.restoreAllMocks();
});

describe('the Plot Inspector When field', () => {
  it('clearing When unschedules the scene in Timeline, end date and story order too', async () => {
    await timeline.setScene('s1', { when: '1989-08-14' });
    await timeline.setScene('s1', { when_end: '1989-08-16' });
    await binder.refresh();
    expect(binder.find('s1')!.node.meta.story_sort).toBe('1989-08-14');
    render(Inspector, {
      props: { node: binder.find('s1')!.node, chapter: 'I', start: null, structure: null, plotlines: [], dyes: new Map(), onopen: () => {}, onclose: () => {} },
    });
    await settle();
    const input = document.querySelector<HTMLInputElement>('[data-testid="plot-inspector-when"]')!;
    expect(input.value).not.toBe('');
    input.value = '';
    await fireEvent.input(input);
    await fireEvent.blur(input);
    await binder.settleMeta();
    await settle();
    expect(backend.callsOf('doc_set_meta').at(-1)).toEqual({ id: 's1', patch: { meta: { story_date: null, story_sort: null } } });
    await timeline.load();
    expect(timeline.item('s1')).toBeNull();
    expect(timeline.snap!.unscheduled.some((u) => u.id === 's1')).toBe(true);
    const meta = binder.find('s1')!.node.meta;
    for (const k of ['when', 'when_end', 'story_date', 'story_sort']) expect(meta[k], k).toBeUndefined();
  });
});
