// Voice input controller: Hotkey default (Ctrl+Space) + opt-in toggleable Wake Word ("Hey Skydive") + TTS.

type SpeechRecognitionCtor = new () => {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((e: any) => void) | null;
  onerror: ((e: any) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
};

function getSpeechCtor(): SpeechRecognitionCtor | null {
  const w = window as unknown as Record<string, SpeechRecognitionCtor | undefined>;
  return w.SpeechRecognition || w.webkitSpeechRecognition || null;
}

export class VoiceController {
  private rec: ReturnType<SpeechRecognitionCtor['prototype']['constructor']> | null = null;
  private wakeRec: any = null;
  public active = false;
  public wakeActive = false;

  public startDictation(
    onPartial: (text: string) => void,
    onFinal: (text: string) => void,
    onEnd: () => void,
  ): boolean {
    const Ctor = getSpeechCtor();
    if (!Ctor) return false;
    this.stopDictation();
    const rec = new Ctor();
    rec.continuous = false;
    rec.interimResults = true;
    rec.lang = 'en-US';
    rec.onresult = (ev: any) => {
      let interim = '';
      let finalText = '';
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        const chunk = ev.results[i][0].transcript;
        if (ev.results[i].isFinal) finalText += chunk;
        else interim += chunk;
      }
      if (interim) onPartial(interim.trim());
      if (finalText) onFinal(finalText.trim());
    };
    rec.onerror = () => {
      this.active = false;
      onEnd();
    };
    rec.onend = () => {
      this.active = false;
      onEnd();
    };
    this.rec = rec;
    this.active = true;
    rec.start();
    return true;
  }

  public stopDictation() {
    if (this.rec) {
      try {
        this.rec.stop();
      } catch {}
      this.rec = null;
    }
    this.active = false;
  }

  public startWakeWord(phrase: string, onWakeCommand: (commandAfterPhrase: string) => void): boolean {
    const Ctor = getSpeechCtor();
    if (!Ctor) return false;
    this.stopWakeWord();
    const target = phrase.trim().toLowerCase() || 'hey skydive';
    const rec = new Ctor();
    rec.continuous = true;
    rec.interimResults = true;
    rec.lang = 'en-US';
    rec.onresult = (ev: any) => {
      for (let i = ev.resultIndex; i < ev.results.length; i++) {
        const txt = String(ev.results[i][0].transcript || '').trim();
        const lower = txt.toLowerCase();
        const idx = lower.indexOf(target);
        if (idx !== -1 && ev.results[i].isFinal) {
          const after = txt.slice(idx + target.length).trim();
          onWakeCommand(after);
        }
      }
    };
    rec.onend = () => {
      if (this.wakeActive) {
        setTimeout(() => {
          try {
            rec.start();
          } catch {}
        }, 350);
      }
    };
    this.wakeRec = rec;
    this.wakeActive = true;
    try {
      rec.start();
    } catch {}
    return true;
  }

  public stopWakeWord() {
    this.wakeActive = false;
    if (this.wakeRec) {
      try {
        this.wakeRec.stop();
      } catch {}
      this.wakeRec = null;
    }
  }
}

export function speakText(text: string) {
  if (!('speechSynthesis' in window)) return;
  try {
    window.speechSynthesis.cancel();
    const u = new SpeechSynthesisUtterance(text);
    u.rate = 1.08;
    window.speechSynthesis.speak(u);
  } catch {}
}

export function stopSpeaking() {
  if ('speechSynthesis' in window) {
    window.speechSynthesis.cancel();
  }
}
