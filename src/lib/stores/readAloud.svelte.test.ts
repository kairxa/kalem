import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { clearMocks } from '@tauri-apps/api/mocks';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { TestBackend } from '../test/mock-adapter';
import { project } from './project.svelte';
import { binder } from './binder.svelte';
import { editorSession } from './editorSession.svelte';
import { readAloud } from './readAloud.svelte';
import { readAloudMark } from '../editor/extensions/readAloudMark';
import type { LocalVoiceInfo, SpeakCallbacks, TtsEngine } from '../writing/ttsEngine';
import { pickVoiceForLang } from '../writing/ttsEngine';

class FakeTtsEngine implements TtsEngine {
  voices: LocalVoiceInfo[] = [];
  supported = true;
  spoken: { text: string; voiceUri: string; rate: number; cb: SpeakCallbacks }[] = [];
  cancels = 0;

  isSupported(): boolean {
    return this.supported;
  }

  async loadLocalVoices(): Promise<LocalVoiceInfo[]> {
    return this.voices.filter((v) => v.localService !== false);
  }

  speak(text: string, voiceUri: string, rate: number, cb: SpeakCallbacks): void {
    this.spoken.push({ text, voiceUri, rate, cb });
  }

  cancel(): void {
    this.cancels++;
  }
}

describe('readAloud store', () => {
  let view: EditorView | null = null;
  let fake: FakeTtsEngine;

  beforeEach(async () => {
    new TestBackend().install();
    await project.open('/home/me/lantern');
    fake = new FakeTtsEngine();
    readAloud.setEngineForTests(fake);
    readAloud.stop();
  });

  afterEach(async () => {
    readAloud.stop();
    readAloud.setEngineForTests(null);
    view?.destroy();
    view = null;
    await project.close();
    clearMocks();
  });

  it('filters strictly to localService voices and flags mismatched book language', async () => {
    const picked = pickVoiceForLang(
      [
        { uri: 'cloud-id', name: 'Cloud ID', lang: 'id-ID', localService: false },
        { uri: 'local-en', name: 'Local EN', lang: 'en-US', localService: true },
      ],
      'id',
      null,
    );
    expect(picked.voice?.uri).toBe('local-en');
    expect(picked.langMatched).toBe(false);

    fake.voices = [{ uri: 'cloud-only', name: 'Cloud', lang: 'en-US', localService: false }];
    const firstId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    await editorSession.open(firstId);
    view = new EditorView({
      state: EditorState.create({ doc: 'First sentence. Second sentence.', extensions: [readAloudMark] }),
    });
    vi.spyOn(editorSession, 'view', 'get').mockReturnValue(view);

    const started = await readAloud.startFromEditor(false);
    expect(started).toBe(false);
    expect(readAloud.state).toBe('unavailable');
  });

  it('pauses on live edit, maps position on resume, ignores stale onEnd, and stops on project session change', async () => {
    fake.voices = [{ uri: 'local-en', name: 'Local EN', lang: 'en-US', localService: true }];
    const firstId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    await editorSession.open(firstId);
    view = new EditorView({
      state: EditorState.create({
        doc: 'First sentence. Second sentence. Third sentence.',
        extensions: [readAloudMark],
      }),
    });
    vi.spyOn(editorSession, 'view', 'get').mockReturnValue(view);

    const started = await readAloud.startFromEditor(false);
    expect(started).toBe(true);
    expect(readAloud.state).toBe('playing');
    expect(fake.spoken).toHaveLength(1);
    const firstCb = fake.spoken[0].cb;

    await readAloud.next();
    expect(readAloud.chunkIndex).toBe(1);
    expect(fake.spoken).toHaveLength(2);
    firstCb.onEnd();
    expect(readAloud.chunkIndex).toBe(1);

    const tr = view.state.update({ changes: { from: 0, insert: 'Prefix. ' } });
    view.dispatch(tr);
    readAloud.onEditorDocChanged(firstId, tr);
    expect(readAloud.state).toBe('paused');

    readAloud.resume();
    await vi.waitFor(() => expect(readAloud.state).toBe('playing'));
    expect(fake.spoken.at(-1)?.text).toContain('Second sentence');

    await project.close();
    expect(readAloud.state).toBe('idle');
  });

  it('remembers voice per language and starts paused when no voice matches the book language', async () => {
    fake.voices = [
      { uri: 'local-en', name: 'Local EN', lang: 'en-US', localService: true },
      { uri: 'local-id', name: 'Local ID', lang: 'id-ID', localService: true },
    ];
    const firstId = binder.rows.find((r) => r.node.kind === 'doc')!.node.id;
    await editorSession.open(firstId);
    view = new EditorView({
      state: EditorState.create({ doc: 'Hello world. Next line.', extensions: [readAloudMark] }),
    });
    vi.spyOn(editorSession, 'view', 'get').mockReturnValue(view);

    await readAloud.startFromEditor(false);
    expect(readAloud.selectedVoiceUri).toBe('local-en');
    expect(readAloud.hasLangVoice).toBe(true);
    expect(readAloud.statusAnnouncement).toBe('Playing');
    readAloud.stop();

    if (project.info) project.info.lang = 'id';
    await readAloud.startFromEditor(false);
    expect(readAloud.selectedVoiceUri).toBe('local-id');
    expect(readAloud.hasLangVoice).toBe(true);
    readAloud.stop();

    if (project.info) project.info.lang = 'ja';
    await readAloud.startFromEditor(false);
    expect(readAloud.hasLangVoice).toBe(false);
    expect(readAloud.state).toBe('paused');
  });
});
