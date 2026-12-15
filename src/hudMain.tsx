import React, { useEffect, useRef, useState } from 'react';
import ReactDOM from 'react-dom/client';
import { Mic, MicOff, Send, Square, Sparkles, X } from 'lucide-react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { api, type ConductorEvent, type ConductorState, type InteractionMode } from './lib/api';
import { VoiceController } from './lib/voice';
import './index.css';

function HudApp() {
  const [text, setText] = useState('');
  const [caption, setCaption] = useState('Ctrl+Space · Ready for voice or command');
  const [state, setState] = useState<ConductorState>('idle');
  const [mode, setMode] = useState<InteractionMode>('drive');
  const [micOn, setMicOn] = useState(false);
  const voiceRef = useRef<VoiceController | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    voiceRef.current = new VoiceController();
    api.getSettings().then((s) => setMode(s.interaction_mode));

    const u1 = api.onConductorEvent((ev: ConductorEvent) => {
      if (ev.type === 'state_changed') setState(ev.state);
      if (ev.type === 'hud_caption') setCaption(ev.text);
      if (ev.type === 'preempted') setCaption(`⚡ ${ev.reason}`);
    });
    const u2 = api.onHotkeySummon(() => {
      inputRef.current?.focus();
    });
    return () => {
      voiceRef.current?.stopDictation();
      u1.then((f) => f());
      u2.then((f) => f());
    };
  }, []);

  const dispatchCommand = async (cmd: string) => {
    const clean = cmd.trim();
    if (!clean) return;
    setText('');
    setCaption(`Running: ${clean}`);
    try {
      let threads = await api.listThreads('pc-control');
      if (threads.length === 0) {
        threads = [await api.createThread('pc-control', 'HUD Quick Command', true)];
      }
      await api.sendPrompt(threads[0].id, 'pc-control', clean, true, null);
    } catch (e: any) {
      setCaption(`Error: ${String(e)}`);
    }
  };

  const toggleMic = () => {
    const vc = voiceRef.current;
    if (!vc) return;
    if (micOn) {
      vc.stopDictation();
      setMicOn(false);
      return;
    }
    const ok = vc.startDictation(
      (p) => setCaption(`🎤 ${p}`),
      (finalTxt) => {
        setMicOn(false);
        dispatchCommand(finalTxt);
      },
      () => setMicOn(false),
    );
    setMicOn(ok);
  };

  return (
    <div
      data-tauri-drag-region
      className="flex h-screen w-screen flex-col justify-center px-3 py-2"
      style={{ background: 'transparent' }}
    >
      <div
        data-tauri-drag-region
        className="flex flex-col gap-1.5 rounded-2xl border border-sky-400/40 bg-[#080d1a]/92 px-3.5 py-2.5 shadow-2xl backdrop-blur-xl"
      >
        <div className="flex items-center gap-2">
          <div data-tauri-drag-region className="flex items-center gap-1.5 text-xs font-semibold text-sky-300">
            <Sparkles className="h-3.5 w-3.5" />
            Skydive
          </div>

          <button
            type="button"
            onClick={toggleMic}
            className={`flex h-7 w-7 items-center justify-center rounded-full ${
              micOn ? 'bg-rose-500 text-white' : 'bg-slate-800 text-slate-200 hover:bg-slate-700'
            }`}
          >
            {micOn ? <MicOff className="h-3.5 w-3.5" /> : <Mic className="h-3.5 w-3.5" />}
          </button>

          <input
            ref={inputRef}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') dispatchCommand(text);
              if (e.key === 'Escape') getCurrentWindow().hide();
            }}
            placeholder="Speak or type any PC command..."
            className="min-w-0 flex-1 bg-transparent text-xs text-white placeholder:text-slate-400 outline-none"
          />

          <select
            value={mode}
            onChange={async (e) => {
              const m = e.target.value as InteractionMode;
              setMode(m);
              await api.setInteractionMode(m);
            }}
            className="rounded-md border border-slate-700 bg-slate-900 px-1.5 py-0.5 text-[10px] text-slate-200"
          >
            <option value="drive">Drive</option>
            <option value="co_work">Co-Work</option>
            <option value="teach">Teach</option>
          </select>

          {state === 'acting' ? (
            <button
              type="button"
              onClick={() => api.stopAgent()}
              className="flex h-7 items-center gap-1 rounded-lg bg-rose-500 px-2 text-[11px] font-semibold text-white"
            >
              <Square className="h-3 w-3" /> Stop
            </button>
          ) : (
            <button
              type="button"
              onClick={() => dispatchCommand(text)}
              className="flex h-7 w-7 items-center justify-center rounded-lg bg-sky-500 text-slate-950"
            >
              <Send className="h-3.5 w-3.5" />
            </button>
          )}

          <button
            type="button"
            onClick={() => getCurrentWindow().hide()}
            className="rounded-md p-1 text-slate-400 hover:text-white"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>

        <div className="truncate text-[11px] text-slate-400">{caption}</div>
      </div>
    </div>
  );
}

ReactDOM.createRoot(document.getElementById('hud-root')!).render(<HudApp />);
