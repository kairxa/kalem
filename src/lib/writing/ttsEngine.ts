export interface LocalVoiceInfo {
  uri: string;
  name: string;
  lang: string;
  localService?: boolean;
}

export interface SpeakCallbacks {
  onEnd: () => void;
  onError: (reason: string) => void;
}

export interface TtsEngine {
  isSupported(): boolean;
  loadLocalVoices(timeoutMs?: number): Promise<LocalVoiceInfo[]>;
  speak(text: string, voiceUri: string, rate: number, cb: SpeakCallbacks): void;
  cancel(): void;
}

function getSpeechSynth(): SpeechSynthesis | null {
  if (typeof window === 'undefined' || !('speechSynthesis' in window)) return null;
  return window.speechSynthesis;
}

export class WebSpeechTtsEngine implements TtsEngine {
  #voices = new Map<string, SpeechSynthesisVoice>();

  isSupported(): boolean {
    return getSpeechSynth() !== null && typeof SpeechSynthesisUtterance !== 'undefined';
  }

  #collectLocal(synth: SpeechSynthesis): LocalVoiceInfo[] {
    this.#voices.clear();
    const list: LocalVoiceInfo[] = [];
    for (const v of synth.getVoices()) {
      if (v.localService !== true) continue;
      this.#voices.set(v.voiceURI, v);
      list.push({ uri: v.voiceURI, name: v.name, lang: v.lang });
    }
    return list;
  }

  loadLocalVoices(timeoutMs = 400): Promise<LocalVoiceInfo[]> {
    const synth = getSpeechSynth();
    if (!synth) return Promise.resolve([]);
    const immediate = this.#collectLocal(synth);
    if (immediate.length > 0) return Promise.resolve(immediate);
    return new Promise((resolve) => {
      let settled = false;
      const finish = () => {
        if (settled) return;
        settled = true;
        synth.removeEventListener('voiceschanged', onChanged);
        clearTimeout(timer);
        resolve(this.#collectLocal(synth));
      };
      const onChanged = () => {
        if (this.#collectLocal(synth).length > 0) finish();
      };
      const timer = setTimeout(finish, timeoutMs);
      synth.addEventListener('voiceschanged', onChanged);
    });
  }

  speak(text: string, voiceUri: string, rate: number, cb: SpeakCallbacks): void {
    const synth = getSpeechSynth();
    if (!synth || typeof SpeechSynthesisUtterance === 'undefined') {
      cb.onError('unsupported');
      return;
    }
    const voice = this.#voices.get(voiceUri);
    if (!voice || voice.localService !== true) {
      cb.onError('no_local_voice');
      return;
    }
    const utt = new SpeechSynthesisUtterance(text);
    utt.voice = voice;
    utt.lang = voice.lang;
    utt.rate = Math.max(0.5, Math.min(2.5, rate));
    utt.onend = () => cb.onEnd();
    utt.onerror = (ev) => {
      if (ev.error === 'canceled' || ev.error === 'interrupted') return;
      cb.onError(ev.error || 'speech_error');
    };
    synth.speak(utt);
  }

  cancel(): void {
    getSpeechSynth()?.cancel();
  }
}

export function pickVoiceForLang(
  voices: LocalVoiceInfo[],
  bookLang: string,
  preferredUri: string | null,
): { voice: LocalVoiceInfo | null; langMatched: boolean; hasLangVoice: boolean } {
  const local = voices.filter((v) => v.localService !== false);
  if (local.length === 0) return { voice: null, langMatched: false, hasLangVoice: false };
  const target = (bookLang || 'en').toLowerCase().split('-')[0];
  const exact = local.find((v) => v.lang.toLowerCase().startsWith(target)) ?? null;
  const hasLangVoice = exact !== null;
  if (preferredUri) {
    const pref = local.find((v) => v.uri === preferredUri);
    if (pref) {
      return { voice: pref, langMatched: pref.lang.toLowerCase().startsWith(target), hasLangVoice };
    }
  }
  if (exact) return { voice: exact, langMatched: true, hasLangVoice: true };
  return { voice: local[0], langMatched: false, hasLangVoice: false };
}
