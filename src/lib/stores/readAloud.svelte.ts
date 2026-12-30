import type { Transaction } from '@codemirror/state';
import { setReadAloudRange } from '../editor/extensions/readAloudMark';
import { markProgrammaticEditorScroll } from '../editor/extensions/typewriter';
import { t } from '../i18n';
import { isMobileOs } from '../platform';
import type { SpokenChunk } from '../writing/readAloudText';
import type { LocalVoiceInfo, TtsEngine } from '../writing/ttsEngine';
import { binder } from './binder.svelte';
import { deskDock } from './deskDock.svelte';
import { editorSession } from './editorSession.svelte';
import { project } from './project.svelte';

type ReadAloudState = 'idle' | 'playing' | 'paused' | 'unavailable';

function baseLangOf(lang: string | undefined | null): string {
  return (lang || 'en').toLowerCase().split('-')[0];
}

class ReadAloudStore {
  state = $state<ReadAloudState>('idle');
  voices = $state<LocalVoiceInfo[]>([]);
  selectedVoiceUri = $state<string | null>(null);
  langMatched = $state(true);
  hasLangVoice = $state(true);
  rate = $state(1.0);
  chunkIndex = $state(0);
  totalChunks = $state(0);
  activeSceneId = $state<string | null>(null);
  activeBlockIndex = $state<number | null>(null);
  statusAnnouncement = $state('');
  userScrolled = $state(false);
  mode = $state<'editor' | 'flow'>('editor');

  #chunks: SpokenChunk[] = [];
  #utteranceGen = 0;
  #startGen = 0;
  #engine: TtsEngine | null = null;
  #customEngine: TtsEngine | null = null;
  #dirtyOffset: number | null = null;
  #voiceByLang = new Map<string, string>();

  constructor() {
    const hook = () => this.stop();
    if (typeof project?.onSession === 'function') project.onSession(hook);
    else queueMicrotask(() => project?.onSession?.(hook));
    deskDock.registerReadAloudStop(() => {
      if (!this.visible) return false;
      this.stop();
      return true;
    });
    if (typeof window !== 'undefined') {
      const teardown = () => this.stop();
      window.addEventListener('pagehide', teardown);
      window.addEventListener('beforeunload', teardown);
    }
  }

  get availableOnPlatform(): boolean {
    return !isMobileOs();
  }

  get visible(): boolean {
    return this.state !== 'idle';
  }

  setEngineForTests(engine: TtsEngine | null): void {
    this.#customEngine = engine;
    this.#engine = engine;
  }

  async #ensureEngine(): Promise<{
    engine: TtsEngine;
    pickVoice: (voices: LocalVoiceInfo[], lang: string, pref: string | null) => {
      voice: LocalVoiceInfo | null;
      langMatched: boolean;
      hasLangVoice: boolean;
    };
  }> {
    const mod = await import('../writing/ttsEngine');
    if (!this.#engine) {
      this.#engine = this.#customEngine ?? new mod.WebSpeechTtsEngine();
    }
    return { engine: this.#engine, pickVoice: mod.pickVoiceForLang };
  }

  #isLiveStart(gen: number, session: number, expectedSceneId?: string): boolean {
    if (gen !== this.#startGen || session !== project.session) return false;
    if (expectedSceneId !== undefined) {
      return editorSession.activeId === expectedSceneId && !deskDock.isChapterFlowOpen();
    }
    return deskDock.isChapterFlowOpen();
  }

  async #prepareVoices(gen: number, session: number, expectedSceneId?: string): Promise<string | null> {
    const { engine, pickVoice } = await this.#ensureEngine();
    if (gen !== this.#startGen || session !== project.session) return null;
    if (!engine.isSupported()) {
      this.state = 'unavailable';
      return null;
    }
    const voices = await engine.loadLocalVoices(400);
    if (!this.#isLiveStart(gen, session, expectedSceneId)) return null;
    this.voices = voices;
    const lang = project.info?.lang ?? 'en';
    const picked = pickVoice(voices, lang, this.#voiceByLang.get(baseLangOf(lang)) ?? null);
    if (!picked.voice) {
      this.state = 'unavailable';
      return null;
    }
    this.selectedVoiceUri = picked.voice.uri;
    this.langMatched = picked.langMatched;
    this.hasLangVoice = picked.hasLangVoice;
    return lang;
  }

  #activeProseId(): string | null {
    if (!this.availableOnPlatform || deskDock.isChapterFlowOpen()) return null;
    const id = editorSession.activeId;
    const hit = id && editorSession.view ? binder.find(id) : null;
    if (!id || !hit || hit.inTrash || hit.node.kind !== 'doc') return null;
    if (hit.node.doc_type && hit.node.doc_type !== 'prose') return null;
    return id;
  }

  async startFromEditor(fromCursor = false): Promise<boolean> {
    const id = this.#activeProseId();
    if (!id) return false;
    const gen = ++this.#startGen;
    const session = project.session;
    const lang = await this.#prepareVoices(gen, session, id);
    if (!lang) return false;

    const textMod = await import('../writing/readAloudText');
    const curView = editorSession.view;
    if (!curView || !this.#isLiveStart(gen, session, id)) return false;
    const chunks = textMod.prepareReadAloudChunks(curView.state.doc.toString(), lang, { sceneId: id });
    if (chunks.length === 0) return false;
    const startIdx = fromCursor ? textMod.findChunkAtOffset(chunks, curView.state.selection.main.from) : 0;

    if (this.activeSceneId && this.activeSceneId !== id) this.#clearEditorHighlight(this.activeSceneId);
    this.#chunks = chunks;
    this.totalChunks = chunks.length;
    this.chunkIndex = startIdx;
    this.activeSceneId = id;
    this.activeBlockIndex = null;
    this.mode = 'editor';
    this.userScrolled = false;
    this.#dirtyOffset = null;
    if (!this.hasLangVoice) {
      this.state = 'paused';
      this.statusAnnouncement = t('readAloud.statusPaused');
      this.#applyEditorHighlight(chunks[startIdx] ?? null);
      return true;
    }
    this.#speakCurrent();
    return true;
  }

  async startFromFlow(
    entries: { id: string; blocks: { text: string; blockIndex: number }[] }[],
  ): Promise<boolean> {
    if (!this.availableOnPlatform) return false;
    const gen = ++this.#startGen;
    const session = project.session;
    const lang = await this.#prepareVoices(gen, session);
    if (!lang) return false;

    const textMod = await import('../writing/readAloudText');
    if (!this.#isLiveStart(gen, session)) return false;
    const chunks: SpokenChunk[] = [];
    for (const entry of entries) {
      for (const blk of entry.blocks) {
        chunks.push(...textMod.prepareReadAloudChunks(blk.text, lang, { sceneId: entry.id, blockIndex: blk.blockIndex }));
      }
    }
    if (chunks.length === 0) return false;
    this.#chunks = chunks;
    this.totalChunks = chunks.length;
    this.chunkIndex = 0;
    this.mode = 'flow';
    this.userScrolled = false;
    this.#dirtyOffset = null;
    if (!this.hasLangVoice) {
      this.state = 'paused';
      this.statusAnnouncement = t('readAloud.statusPaused');
      this.activeSceneId = chunks[0].sceneId ?? null;
      this.activeBlockIndex = chunks[0].blockIndex ?? null;
      return true;
    }
    this.#speakCurrent();
    return true;
  }

  #speakCurrent(): void {
    const engine = this.#engine;
    const voiceUri = this.selectedVoiceUri;
    const chunk = this.#chunks[this.chunkIndex];
    if (!engine || !voiceUri || !chunk) {
      this.stop();
      return;
    }
    const gen = ++this.#utteranceGen;
    engine.cancel();
    this.state = 'playing';
    this.statusAnnouncement = t('readAloud.statusPlaying');
    this.activeSceneId = chunk.sceneId ?? this.activeSceneId;
    this.activeBlockIndex = chunk.blockIndex ?? null;
    this.#applyEditorHighlight(chunk);

    engine.speak(chunk.text, voiceUri, this.rate, {
      onEnd: () => {
        if (gen !== this.#utteranceGen || this.state !== 'playing') return;
        if (this.chunkIndex + 1 < this.#chunks.length) {
          this.chunkIndex++;
          this.#speakCurrent();
        } else {
          this.stop();
        }
      },
      onError: () => {
        if (gen !== this.#utteranceGen) return;
        this.pause();
      },
    });
  }

  #scrollChunkIntoView(view: NonNullable<typeof editorSession.view>, from: number): void {
    try {
      const coords = view.coordsAtPos(Math.min(from, view.state.doc.length));
      const scroller = coords ? view.dom.closest('.scroller') : null;
      if (!coords || !scroller) return;
      const rect = scroller.getBoundingClientRect();
      if (coords.top < rect.top + 80 || coords.bottom > rect.bottom - 120) {
        markProgrammaticEditorScroll();
        scroller.scrollTop += coords.top - (rect.top + rect.height * 0.35);
      }
    } catch {
    }
  }

  #clearEditorHighlight(sceneId: string | null): void {
    if (!sceneId) return;
    editorSession.update(sceneId, { effects: setReadAloudRange.of(null) });
  }

  #applyEditorHighlight(chunk: SpokenChunk | null): void {
    if (this.mode !== 'editor') return;
    const targetId = this.activeSceneId;
    if (!targetId) return;
    if (!chunk) {
      this.#clearEditorHighlight(targetId);
      return;
    }
    const view = editorSession.view;
    if (!view || editorSession.activeId !== targetId) {
      editorSession.update(targetId, {
        effects: setReadAloudRange.of({ from: chunk.from, to: chunk.to }),
      });
      return;
    }
    view.dispatch({
      effects: setReadAloudRange.of({ from: chunk.from, to: chunk.to }),
    });
    if (!this.userScrolled) {
      this.#scrollChunkIntoView(view, chunk.from);
    }
  }

  async #resegmentIfDirty(): Promise<boolean> {
    if (this.mode !== 'editor' || this.#dirtyOffset === null) return true;
    const gen = ++this.#startGen;
    const session = project.session;
    const id = this.activeSceneId;
    const view = editorSession.view;
    if (!view || editorSession.activeId !== id) {
      this.stop();
      return false;
    }
    const dirtyOffset = this.#dirtyOffset;
    const textMod = await import('../writing/readAloudText');
    if (gen !== this.#startGen || session !== project.session) return false;
    const curView = editorSession.view;
    if (!curView || editorSession.activeId !== id) {
      this.stop();
      return false;
    }
    const lang = project.info?.lang ?? 'en';
    const chunks = textMod.prepareReadAloudChunks(curView.state.doc.toString(), lang, {
      sceneId: id ?? undefined,
    });
    if (chunks.length === 0) {
      this.stop();
      return false;
    }
    this.#chunks = chunks;
    this.totalChunks = chunks.length;
    this.chunkIndex = textMod.findChunkAtOffset(chunks, dirtyOffset);
    this.#dirtyOffset = null;
    return true;
  }

  pause(): void {
    if (this.state !== 'playing') return;
    this.#utteranceGen++;
    this.#engine?.cancel();
    this.state = 'paused';
    this.statusAnnouncement = t('readAloud.statusPaused');
  }

  async resume(): Promise<void> {
    if (this.state !== 'paused') return;
    this.userScrolled = false;
    if (!(await this.#resegmentIfDirty())) return;
    if (this.state !== 'paused') return;
    this.#speakCurrent();
  }

  togglePlayPause(): void {
    if (this.state === 'playing') this.pause();
    else if (this.state === 'paused') void this.resume();
  }

  async prev(): Promise<void> {
    if (this.state !== 'playing' && this.state !== 'paused') return;
    this.userScrolled = false;
    if (!(await this.#resegmentIfDirty())) return;
    this.chunkIndex = Math.max(0, this.chunkIndex - 1);
    const cur = this.#chunks[this.chunkIndex] ?? null;
    this.activeSceneId = cur?.sceneId ?? this.activeSceneId;
    this.activeBlockIndex = cur?.blockIndex ?? null;
    if (this.state === 'playing') this.#speakCurrent();
    else this.#applyEditorHighlight(cur);
  }

  async next(): Promise<void> {
    if (this.state !== 'playing' && this.state !== 'paused') return;
    this.userScrolled = false;
    if (!(await this.#resegmentIfDirty())) return;
    if (this.chunkIndex + 1 >= this.#chunks.length) return;
    this.chunkIndex++;
    const cur = this.#chunks[this.chunkIndex] ?? null;
    this.activeSceneId = cur?.sceneId ?? this.activeSceneId;
    this.activeBlockIndex = cur?.blockIndex ?? null;
    if (this.state === 'playing') this.#speakCurrent();
    else this.#applyEditorHighlight(cur);
  }

  setRate(rate: number): void {
    this.rate = Math.max(0.75, Math.min(2.0, rate));
    if (this.state === 'playing') this.#speakCurrent();
  }

  setVoice(uri: string): void {
    const found = this.voices.find((v) => v.uri === uri);
    if (!found) return;
    this.selectedVoiceUri = uri;
    const langKey = baseLangOf(project.info?.lang);
    this.#voiceByLang.set(langKey, uri);
    this.langMatched = found.lang.toLowerCase().startsWith(langKey);
    if (this.state === 'playing') this.#speakCurrent();
  }

  markUserScrolled(): void {
    if (this.state === 'playing') this.userScrolled = true;
  }

  onEditorDocChanged(docId: string, tr: Transaction): void {
    if (this.mode !== 'editor' || this.activeSceneId !== docId) return;
    if (this.state !== 'playing' && this.state !== 'paused') return;
    if (!tr.docChanged) return;
    const cur = this.#chunks[this.chunkIndex];
    const basePos = this.#dirtyOffset ?? cur?.from ?? 0;
    this.#dirtyOffset = Math.max(0, Math.min(tr.changes.mapPos(basePos, 1), tr.state.doc.length));
    if (this.state === 'playing') this.pause();
  }

  onActiveSceneChanged(docId: string | null): void {
    if (this.mode !== 'editor' || this.state === 'idle') return;
    if (docId !== this.activeSceneId) this.stop();
  }

  stop(): void {
    this.#startGen++;
    if (this.state === 'idle' && this.#chunks.length === 0) return;
    this.#utteranceGen++;
    this.#engine?.cancel();
    if (this.mode === 'editor') this.#clearEditorHighlight(this.activeSceneId);
    this.#chunks = [];
    this.totalChunks = 0;
    this.chunkIndex = 0;
    this.activeSceneId = null;
    this.activeBlockIndex = null;
    this.#dirtyOffset = null;
    this.userScrolled = false;
    this.state = 'idle';
    this.statusAnnouncement = t('readAloud.statusStopped');
  }
}

export const readAloud = new ReadAloudStore();
