import React, { useEffect, useRef, useState } from 'react';
import { open } from '@tauri-apps/plugin-dialog';
import { marked } from 'marked';
import {
  Monitor,
  FolderOpen,
  Plus,
  Send,
  Mic,
  MicOff,
  Square,
  Sparkles,
  Cpu,
  Plug,
  Eye,
  Settings,
  ShieldAlert,
  ShieldCheck,
  Radio,
  Layers,
  FileCode2,
  Folder,
  ChevronRight,
  ChevronDown,
  Zap,
  Lock,
  Unlock,
  Check,
  X,
  PanelRight,
  Gauge,
  MessageSquarePlus,
  Trash2,
} from 'lucide-react';
import {
  api,
  type ActionTimelineEntry,
  type AppSettings,
  type ChatMessage,
  type ChatThread,
  type ConductorEvent,
  type ConductorState,
  type CursorSpeed,
  type DownloadProgress,
  type HardwareProfile,
  type InteractionMode,
  type ModelEntry,
  type ModelPreset,
  type PendingConfirmation,
  type ProjectFileEntry,
  type ScreenDigest,
  type TelemetrySnapshot,
  type WorkspaceProject,
} from './lib/api';
import { VoiceController, speakText, stopSpeaking } from './lib/voice';
import { FirstRunWizard } from './components/FirstRunWizard';
import { ModelsPanel } from './components/ModelsPanel';
import { McpAndSkillsPanel } from './components/McpAndSkillsPanel';
import { PerceptionPanel } from './components/PerceptionPanel';

type NavTab = 'workspace' | 'models' | 'mcp' | 'vision' | 'settings';

const MODES: { id: InteractionMode; label: string; tip: string }[] = [
  { id: 'drive', label: 'Drive', tip: 'Direct PC & project control at chosen speed' },
  { id: 'co_work', label: 'Co-Work', tip: 'Zero mouse hijack: UIA, keyboard, shell & MCP only' },
  { id: 'teach', label: 'Teach', tip: 'Draws circles/captions & guides you without clicking' },
  { id: 'watch', label: 'Watch', tip: 'Passive monitor & alerts' },
  { id: 'record', label: 'Record', tip: 'Record actions into a reusable Skill' },
];

const SPEEDS: CursorSpeed[] = ['teach', 'normal', 'fast', 'fastest'];

export default function App() {
  const [nav, setNav] = useState<NavTab>('workspace');
  const [rightOpen, setRightOpen] = useState(true);
  const [rightTab, setRightTab] = useState<'editor' | 'vision' | 'telemetry'>('vision');

  const [hardware, setHardware] = useState<HardwareProfile | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [presets, setPresets] = useState<ModelPreset[]>([]);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [engineReady, setEngineReady] = useState(false);
  const [downloads, setDownloads] = useState<Record<string, DownloadProgress>>({});

  // Antigravity-style Workspaces: PC Control + Local Projects
  const [projects, setProjects] = useState<WorkspaceProject[]>([]);
  const [activeProjectId, setActiveProjectId] = useState<string>('pc-control');
  const [projectFiles, setProjectFiles] = useState<ProjectFileEntry[]>([]);
  const [openFilePath, setOpenFilePath] = useState<string | null>(null);
  const [openFileContent, setOpenFileContent] = useState<string>('');
  const [fileDirty, setFileDirty] = useState(false);

  // Conversations & Streaming
  const [threads, setThreads] = useState<ChatThread[]>([]);
  const [activeThreadId, setActiveThreadId] = useState<string | null>(null);
  const [messages, setMessages] = useState<ChatMessage[]>([]);
  const [input, setInput] = useState('');
  const [liveScreenOn, setLiveScreenOn] = useState(true);
  const [streamingText, setStreamingText] = useState('');
  const [streamingThinking, setStreamingThinking] = useState('');
  const [streamingActions, setStreamingActions] = useState<ActionTimelineEntry[]>([]);
  const [conductorState, setConductorState] = useState<ConductorState>('idle');
  const [pendingConfirm, setPendingConfirm] = useState<PendingConfirmation | null>(null);
  const [banner, setBanner] = useState<string | null>(null);

  // Live Vision & Telemetry
  const [digest, setDigest] = useState<ScreenDigest | null>(null);
  const [previewJpeg, setPreviewJpeg] = useState<string | null>(null);
  const [telemetry, setTelemetry] = useState<TelemetrySnapshot | null>(null);

  // Voice & Wake Word
  const voiceRef = useRef<VoiceController | null>(null);
  const [micActive, setMicActive] = useState(false);
  const [partialVoice, setPartialVoice] = useState('');
  const chatEndRef = useRef<HTMLDivElement>(null);

  const activeProject = projects.find((p) => p.id === activeProjectId) ?? null;

  const refreshRegistry = async () => {
    const [pr, mo, eng] = await api.listRegistry();
    setPresets(pr);
    setModels(mo);
    setEngineReady(eng);
    setTelemetry(await api.getTelemetry());
  };

  const loadProjectContext = async (project: WorkspaceProject) => {
    setActiveProjectId(project.id);
    if (project.root_path) {
      try {
        const files = await api.listProjectFiles(project.root_path);
        setProjectFiles(files);
        setRightTab('editor');
      } catch {
        setProjectFiles([]);
      }
    } else {
      setProjectFiles([]);
      setOpenFilePath(null);
      setRightTab('vision');
    }

    let list = await api.listThreads(project.id);
    if (list.length === 0) {
      const created = await api.createThread(
        project.id,
        project.kind === 'pc_control' ? 'Live Desktop Session' : `${project.name} Session`,
        project.kind === 'pc_control',
      );
      list = [created];
    }
    setThreads(list);
    setActiveThreadId(list[0].id);
    setLiveScreenOn(project.kind === 'pc_control' ? true : list[0].live_screen_enabled);
    setMessages(await api.listMessages(list[0].id));
  };

  useEffect(() => {
    voiceRef.current = new VoiceController();

    (async () => {
      try {
        const hasTauri = typeof (window as any).__TAURI_INTERNALS__ !== 'undefined';
        if (!hasTauri) {
          setBanner('Error: __TAURI_INTERNALS__ is undefined (not running inside Tauri IPC bridge)');
          return;
        }
        const st = await api.getSettings();
        setSettings(st);
        const [hw, projs] = await Promise.all([
          api.getHardwareProfile().catch(() => null),
          api.listProjects().catch(() => []),
        ]);
        if (hw) setHardware(hw);
        setProjects(projs);
        await refreshRegistry().catch((e) => setBanner(`Registry warning: ${String(e)}`));
        if (projs.length > 0) {
          await loadProjectContext(projs[0]);
        }
      } catch (e: any) {
        setBanner(`Startup error: ${e?.stack || String(e)}`);
      }
    })();

    const unlistenDownload = api.onDownloadProgress((p) => {
      setDownloads((prev) => ({ ...prev, [p.task_id]: p }));
    });

    const unlistenConductor = api.onConductorEvent((ev: ConductorEvent) => {
      switch (ev.type) {
        case 'state_changed':
          setConductorState(ev.state);
          break;
        case 'stream_chunk':
          setStreamingText((prev) => prev + ev.text);
          break;
        case 'thinking_chunk':
          setStreamingThinking((prev) => prev + ev.text);
          break;
        case 'action_logged':
          setStreamingActions((prev) => [...prev, ev.entry]);
          break;
        case 'confirm_required':
          setPendingConfirm(ev.pending);
          break;
        case 'digest_updated':
          setDigest(ev.digest);
          break;
        case 'preempted':
          stopSpeaking();
          setBanner(`⚡ ${ev.reason} (${ev.override_ms} ms)`);
          break;
        case 'speak':
          speakText(ev.text);
          break;
        case 'run_finished':
          setStreamingText('');
          setStreamingThinking('');
          setStreamingActions([]);
          setMessages((prev) => [...prev.filter((m) => m.id !== ev.message.id), ev.message]);
          api.getTelemetry().then(setTelemetry);
          break;
        case 'run_error':
          setStreamingText('');
          setStreamingThinking('');
          setStreamingActions([]);
          setBanner(`Error: ${ev.error}`);
          break;
      }
    });

    const interval = setInterval(() => {
      api.getTelemetry().then(setTelemetry).catch(() => {});
    }, 2500);

    return () => {
      clearInterval(interval);
      voiceRef.current?.stopDictation();
      voiceRef.current?.stopWakeWord();
      unlistenDownload.then((f) => f());
      unlistenConductor.then((f) => f());
    };
  }, []);

  // Sync opt-in Wake Word listener whenever setting toggles
  useEffect(() => {
    if (!settings || !voiceRef.current) return;
    if (settings.voice.wake_word_enabled) {
      voiceRef.current.startWakeWord(settings.voice.wake_word_phrase, (cmd) => {
        if (cmd) {
          handleSend(cmd);
        } else {
          toggleMic();
        }
      });
    } else {
      voiceRef.current.stopWakeWord();
    }
  }, [settings?.voice.wake_word_enabled, settings?.voice.wake_word_phrase]);

  useEffect(() => {
    chatEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages, streamingText, streamingActions]);

  const handleAddProject = async () => {
    const selected = await open({ directory: true, multiple: false, title: 'Select Project Folder' });
    if (typeof selected === 'string' && selected) {
      const proj = await api.addProject(selected);
      const list = await api.listProjects();
      setProjects(list);
      await loadProjectContext(proj);
      setNav('workspace');
    }
  };

  const handleOpenFile = async (entry: ProjectFileEntry) => {
    if (entry.is_dir) {
      const sub = await api.listProjectFiles(entry.path);
      setProjectFiles(sub);
      return;
    }
    const content = await api.readProjectFile(entry.path);
    setOpenFilePath(entry.path);
    setOpenFileContent(content);
    setFileDirty(false);
    setRightOpen(true);
    setRightTab('editor');
  };

  const handleSend = async (overrideText?: string) => {
    const text = (overrideText ?? input).trim();
    if (!text || !activeThreadId) return;
    setBanner(null);
    if (!overrideText) setInput('');
    setPartialVoice('');
    setStreamingText('');
    setStreamingThinking('');
    setStreamingActions([]);

    const optimisticUser: ChatMessage = {
      id: `local-${Date.now()}`,
      thread_id: activeThreadId,
      parent_id: messages.length ? messages[messages.length - 1].id : null,
      role: 'user',
      content: text,
      thinking: null,
      model_id: null,
      attachments: [],
      actions: [],
      created_at: new Date().toISOString(),
    };
    setMessages((prev) => [...prev, optimisticUser]);

    try {
      await api.sendPrompt(activeThreadId, activeProjectId, text, liveScreenOn, optimisticUser.parent_id);
      const synced = await api.listMessages(activeThreadId);
      setMessages(synced);
    } catch (e: any) {
      setBanner(String(e));
    }
  };

  const toggleMic = () => {
    const vc = voiceRef.current;
    if (!vc) return;
    if (micActive) {
      vc.stopDictation();
      setMicActive(false);
      return;
    }
    stopSpeaking();
    const ok = vc.startDictation(
      (partial) => setPartialVoice(partial),
      (finalText) => {
        setMicActive(false);
        setPartialVoice('');
        handleSend(finalText);
      },
      () => setMicActive(false),
    );
    setMicActive(ok);
    if (!ok) {
      setBanner('WebView SpeechRecognition unavailable on this system; use typed input or local STT.');
    }
  };

  const handleCaptureNow = async () => {
    const [d, jpg] = await api.captureScreenNow();
    setDigest(d);
    setPreviewJpeg(jpg);
    setRightOpen(true);
    setRightTab('vision');
  };

  const updateSettings = async (patch: Partial<AppSettings>) => {
    if (!settings) return;
    const next = { ...settings, ...patch };
    await api.saveSettings(next);
    setSettings(next);
  };

  if (!settings) {
    return (
      <div className="flex h-dvh flex-col items-center justify-center gap-3 bg-[#080c14] p-6 text-sm text-slate-400">
        <div>Initializing OpenSkyDive native core...</div>
        {banner && (
          <pre className="max-w-xl whitespace-pre-wrap rounded-xl border border-rose-500/40 bg-rose-950/40 p-4 text-xs text-rose-200">
            {banner}
          </pre>
        )}
      </div>
    );
  }

  return (
    <div className="grid h-dvh w-full grid-cols-[260px_1fr_auto] grid-rows-[48px_1fr] bg-[#080c14] text-slate-100">
      {/* First-Run Hardware Probe & Model Download Wizard */}
      {!settings.first_run_complete && (
        <FirstRunWizard
          hardware={hardware}
          presets={presets}
          models={models}
          engineReady={engineReady}
          settings={settings}
          downloads={downloads}
          onComplete={(updated) => setSettings(updated)}
          onRefreshRegistry={refreshRegistry}
        />
      )}

      {/* TOP COMMAND BAR (Spans all columns) */}
      <header className="col-span-3 flex items-center justify-between gap-3 border-b border-slate-800/80 bg-[#0b101d] px-4">
        <div className="flex items-center gap-3">
          <div className="flex items-center gap-2">
            <div className="flex h-7 w-7 items-center justify-center rounded-lg bg-gradient-to-br from-sky-400 to-indigo-500 text-slate-950 shadow shadow-sky-500/30">
              <Sparkles className="h-4 w-4" />
            </div>
            <span className="text-sm font-semibold tracking-tight text-white">OpenSkyDive</span>
          </div>

          <span className="h-4 w-px bg-slate-800" />

          {/* Active Context Pill: PC Control vs Project */}
          <div className="flex items-center gap-1.5 rounded-full border border-slate-700/80 bg-slate-900/90 px-2.5 py-1 text-xs">
            {activeProject?.kind === 'pc_control' ? (
              <Monitor className="h-3.5 w-3.5 text-sky-400" />
            ) : (
              <FolderOpen className="h-3.5 w-3.5 text-indigo-400" />
            )}
            <span className="max-w-[180px] truncate font-medium text-slate-200">
              {activeProject?.name ?? 'PC Control'}
            </span>
            <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300">
              Direct · No Sandbox
            </span>
          </div>
        </div>

        {/* Center Mode Switcher */}
        <div className="hidden items-center gap-1 rounded-xl border border-slate-800 bg-slate-950/70 p-0.5 md:flex">
          {MODES.map((m) => (
            <button
              key={m.id}
              type="button"
              title={m.tip}
              onClick={async () => {
                const s = await api.setInteractionMode(m.id);
                setSettings(s);
              }}
              className={`rounded-lg px-2.5 py-1 text-[11px] font-medium transition ${
                settings.interaction_mode === m.id
                  ? 'bg-sky-500/20 text-sky-200 ring-1 ring-sky-400/40'
                  : 'text-slate-400 hover:text-slate-200'
              }`}
            >
              {m.label}
            </button>
          ))}
        </div>

        {/* Right Controls: Speed, Local-Only, HUD, Stop */}
        <div className="flex items-center gap-2">
          <div className="hidden items-center gap-1 rounded-lg border border-slate-800 bg-slate-900/70 px-2 py-1 text-[11px] xl:flex">
            <Gauge className="h-3 w-3 text-slate-400" />
            <select
              value={settings.cursor_speed}
              onChange={async (e) => {
                const s = await api.setCursorSpeed(e.target.value as CursorSpeed);
                setSettings(s);
              }}
              className="bg-transparent text-slate-200 outline-none"
            >
              {SPEEDS.map((sp) => (
                <option key={sp} value={sp} className="bg-slate-900">
                  Speed: {sp}
                </option>
              ))}
            </select>
          </div>

          <button
            type="button"
            title="Hard-blocks all cloud HTTP egress inside Rust"
            onClick={() => updateSettings({ local_only: !settings.local_only })}
            className={`inline-flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium ${
              settings.local_only
                ? 'border-emerald-500/40 bg-emerald-500/15 text-emerald-200'
                : 'border-slate-800 bg-slate-900 text-slate-400 hover:text-slate-200'
            }`}
          >
            {settings.local_only ? <Lock className="h-3 w-3" /> : <Unlock className="h-3 w-3" />}
            {settings.local_only ? 'Local Only' : 'Hybrid'}
          </button>

          <button
            type="button"
            onClick={() => api.toggleHudWindow()}
            title="Toggle floating Skydive HUD pill (Global Hotkey: Ctrl+Space)"
            className="inline-flex items-center gap-1 rounded-lg border border-sky-500/30 bg-sky-500/10 px-2.5 py-1 text-[11px] font-medium text-sky-200 hover:bg-sky-500/20"
          >
            <Radio className="h-3 w-3" /> HUD ({settings.voice.hotkey})
          </button>

          {conductorState === 'acting' && (
            <button
              type="button"
              onClick={() => api.stopAgent()}
              className="inline-flex items-center gap-1 rounded-lg bg-rose-500 px-2.5 py-1 text-[11px] font-semibold text-white hover:bg-rose-400"
            >
              <Square className="h-3 w-3" /> Stop (Esc×2)
            </button>
          )}

          <button
            type="button"
            onClick={() => setRightOpen((o) => !o)}
            className="rounded-lg border border-slate-800 p-1.5 text-slate-400 hover:bg-slate-800 hover:text-white"
            title="Toggle Inspector Panel"
          >
            <PanelRight className="h-3.5 w-3.5" />
          </button>
        </div>
      </header>

      {/* LEFT SIDEBAR: ANTIGRAVITY-STYLE WORKSPACE & PROJECT SWITCHER */}
      <aside className="flex min-h-0 flex-col border-r border-slate-800/80 bg-[#0a0f1b]">
        {/* Navigation Rail */}
        <nav className="grid grid-cols-5 gap-1 border-b border-slate-800/70 p-2">
          {[
            { id: 'workspace', icon: Sparkles, label: 'Studio' },
            { id: 'models', icon: Cpu, label: 'Models' },
            { id: 'mcp', icon: Plug, label: 'MCP/Skills' },
            { id: 'vision', icon: Eye, label: 'Vision' },
            { id: 'settings', icon: Settings, label: 'Config' },
          ].map((item) => {
            const Icon = item.icon;
            const active = nav === item.id;
            return (
              <button
                key={item.id}
                type="button"
                onClick={() => setNav(item.id as NavTab)}
                title={item.label}
                className={`flex flex-col items-center gap-0.5 rounded-lg py-1.5 text-[10px] font-medium transition ${
                  active
                    ? 'bg-sky-500/18 text-sky-300'
                    : 'text-slate-400 hover:bg-slate-800/60 hover:text-slate-200'
                }`}
              >
                <Icon className="h-3.5 w-3.5" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>

        {/* Workspaces: PC Control + Projects */}
        <div className="osd-scroll flex-1 space-y-4 p-3">
          <div>
            <div className="mb-1.5 flex items-center justify-between px-1">
              <span className="text-[10px] font-semibold uppercase tracking-wider text-slate-500">
                Workspaces
              </span>
              <button
                type="button"
                onClick={handleAddProject}
                className="inline-flex items-center gap-1 rounded-md bg-slate-800/90 px-1.5 py-0.5 text-[10px] font-medium text-sky-300 hover:bg-slate-700"
              >
                <Plus className="h-3 w-3" /> Open Project
              </button>
            </div>
            <div className="space-y-1">
              {projects.map((p) => {
                const active = p.id === activeProjectId;
                return (
                  <div
                    key={p.id}
                    className={`group flex items-center justify-between rounded-lg px-2.5 py-2 text-xs transition ${
                      active
                        ? 'bg-sky-500/15 text-white ring-1 ring-sky-500/35'
                        : 'text-slate-300 hover:bg-slate-800/50'
                    }`}
                  >
                    <button
                      type="button"
                      onClick={() => {
                        loadProjectContext(p);
                        setNav('workspace');
                      }}
                      className="flex min-w-0 flex-1 items-center gap-2 text-left"
                    >
                      {p.kind === 'pc_control' ? (
                        <Monitor className="h-3.5 w-3.5 shrink-0 text-sky-400" />
                      ) : (
                        <FolderOpen className="h-3.5 w-3.5 shrink-0 text-indigo-400" />
                      )}
                      <div className="min-w-0">
                        <div className="truncate font-medium">{p.name}</div>
                        <div className="truncate text-[10px] text-slate-500">
                          {p.kind === 'pc_control' ? 'Control entire Windows PC' : p.root_path}
                        </div>
                      </div>
                    </button>
                    {p.kind !== 'pc_control' && (
                      <button
                        type="button"
                        onClick={async () => {
                          await api.removeProject(p.id);
                          const list = await api.listProjects();
                          setProjects(list);
                          if (active && list[0]) loadProjectContext(list[0]);
                        }}
                        className="hidden rounded p-1 text-slate-500 hover:text-rose-300 group-hover:block"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    )}
                  </div>
                );
              })}
            </div>
          </div>

          {/* Conversations in Active Workspace */}
          <div>
            <div className="mb-1.5 flex items-center justify-between px-1">
              <span className="text-[10px] font-semibold uppercase tracking-wider text-slate-500">
                Sessions
              </span>
              <button
                type="button"
                onClick={async () => {
                  const t = await api.createThread(
                    activeProjectId,
                    `Session ${threads.length + 1}`,
                    activeProject?.kind === 'pc_control',
                  );
                  setThreads((prev) => [t, ...prev]);
                  setActiveThreadId(t.id);
                  setMessages([]);
                }}
                className="rounded p-0.5 text-slate-400 hover:bg-slate-800 hover:text-white"
                title="New Session"
              >
                <MessageSquarePlus className="h-3.5 w-3.5" />
              </button>
            </div>
            <div className="space-y-1">
              {threads.map((t) => (
                <button
                  key={t.id}
                  type="button"
                  onClick={async () => {
                    setActiveThreadId(t.id);
                    setMessages(await api.listMessages(t.id));
                    setNav('workspace');
                  }}
                  className={`w-full truncate rounded-lg px-2.5 py-1.5 text-left text-xs ${
                    t.id === activeThreadId
                      ? 'bg-slate-800 text-white'
                      : 'text-slate-400 hover:bg-slate-800/40 hover:text-slate-200'
                  }`}
                >
                  {t.title}
                </button>
              ))}
            </div>
          </div>

          {/* Project File Tree (shown when a local Project is selected!) */}
          {activeProject?.root_path && (
            <div>
              <div className="mb-1.5 flex items-center justify-between px-1">
                <span className="text-[10px] font-semibold uppercase tracking-wider text-slate-500">
                  Project Files
                </span>
                <button
                  type="button"
                  onClick={async () => {
                    if (activeProject.root_path) {
                      setProjectFiles(await api.listProjectFiles(activeProject.root_path));
                    }
                  }}
                  className="text-[10px] text-sky-400 hover:underline"
                >
                  Root
                </button>
              </div>
              <div className="space-y-0.5">
                {projectFiles.map((f) => (
                  <button
                    key={f.path}
                    type="button"
                    onClick={() => handleOpenFile(f)}
                    className={`flex w-full items-center gap-1.5 rounded-md px-2 py-1 text-left text-xs ${
                      openFilePath === f.path
                        ? 'bg-indigo-500/20 text-indigo-200'
                        : 'text-slate-300 hover:bg-slate-800/50'
                    }`}
                  >
                    {f.is_dir ? (
                      <Folder className="h-3.5 w-3.5 shrink-0 text-amber-300/80" />
                    ) : (
                      <FileCode2 className="h-3.5 w-3.5 shrink-0 text-sky-400/80" />
                    )}
                    <span className="truncate">{f.name}</span>
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>

        {/* Bottom Active Model Status Card */}
        <div className="border-t border-slate-800/80 bg-[#090e1a] p-3">
          <button
            type="button"
            onClick={() => setNav('models')}
            className="flex w-full items-center justify-between rounded-lg border border-slate-800 bg-slate-900/70 px-2.5 py-2 text-left hover:border-sky-500/40"
          >
            <div className="min-w-0">
              <div className="flex items-center gap-1.5 text-[11px] font-medium text-white">
                <span
                  className={`h-2 w-2 rounded-full ${
                    telemetry?.sidecar_running || settings.active_provider !== 'llama_sidecar'
                      ? 'bg-emerald-400'
                      : 'bg-amber-400'
                  }`}
                />
                <span className="truncate">{settings.active_conductor_model}</span>
              </div>
              <div className="truncate text-[10px] text-slate-400">
                Provider: {settings.active_provider} · {settings.execution_mode}
              </div>
            </div>
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-slate-500" />
          </button>
        </div>
      </aside>

      {/* CENTER STAGE */}
      <main className="flex min-h-0 min-w-0 flex-col bg-[#080c14]">
        {nav === 'models' && (
          <ModelsPanel
            hardware={hardware}
            presets={presets}
            models={models}
            engineReady={engineReady}
            sidecarRunning={telemetry?.sidecar_running ?? false}
            settings={settings}
            downloads={downloads}
            onSettingsChange={setSettings}
            onRefresh={refreshRegistry}
          />
        )}

        {nav === 'mcp' && (
          <McpAndSkillsPanel
            onRunSkillPrompt={(p) => {
              setNav('workspace');
              handleSend(p);
            }}
          />
        )}

        {nav === 'vision' && (
          <PerceptionPanel digest={digest} previewJpeg={previewJpeg} onCapture={handleCaptureNow} />
        )}

        {nav === 'settings' && (
          <div className="osd-scroll h-full space-y-5 p-6">
            <h2 className="text-lg font-semibold text-white">Voice, Safety &amp; Workspace Settings</h2>

            <div className="space-y-3 rounded-xl border border-slate-800 bg-slate-900/50 p-4">
              <div className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Voice Activation (Hotkey Default + Opt-In Wake Word)
              </div>
              <div className="flex items-center justify-between text-xs">
                <div>
                  <div className="font-medium text-white">Global Summon Hotkey</div>
                  <div className="text-slate-400">Default activation across Windows</div>
                </div>
                <span className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-1 font-mono text-sky-300">
                  {settings.voice.hotkey}
                </span>
              </div>

              <label className="flex cursor-pointer items-center justify-between text-xs">
                <div>
                  <div className="font-medium text-white">Wake Word Listening</div>
                  <div className="text-slate-400">Hands-free trigger phrase when enabled</div>
                </div>
                <input
                  type="checkbox"
                  checked={settings.voice.wake_word_enabled}
                  onChange={(e) =>
                    updateSettings({
                      voice: { ...settings.voice, wake_word_enabled: e.target.checked },
                    })
                  }
                  className="h-4 w-4 accent-sky-500"
                />
              </label>

              <div className="flex items-center justify-between gap-4 text-xs">
                <span className="text-slate-300">Wake Word Phrase</span>
                <input
                  value={settings.voice.wake_word_phrase}
                  onChange={(e) =>
                    updateSettings({
                      voice: { ...settings.voice, wake_word_phrase: e.target.value },
                    })
                  }
                  className="w-52 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1 text-white"
                />
              </div>

              <label className="flex cursor-pointer items-center justify-between text-xs">
                <div>
                  <div className="font-medium text-white">Spoken Voice Output (TTS)</div>
                  <div className="text-slate-400">Speak agent narration &amp; Teach Mode guidance</div>
                </div>
                <input
                  type="checkbox"
                  checked={settings.voice.tts_enabled}
                  onChange={(e) =>
                    updateSettings({
                      voice: { ...settings.voice, tts_enabled: e.target.checked },
                    })
                  }
                  className="h-4 w-4 accent-sky-500"
                />
              </label>
            </div>

            <div className="space-y-3 rounded-xl border border-slate-800 bg-slate-900/50 p-4">
              <div className="text-xs font-semibold uppercase tracking-wider text-slate-400">
                Safety &amp; Privacy Guardrails
              </div>
              <div className="text-xs text-slate-300">
                <strong>No Sandbox:</strong> Direct native access to PC &amp; selected projects. Physical mouse
                movement (&gt;4px) or <strong>Double-Esc</strong> immediately preempts the agent in &lt;10 ms.
              </div>
              <div className="text-xs text-slate-400">
                <strong>Sensitive Windows (Auto-Redacted in RAM):</strong> {settings.sensitive_apps.join(', ')}
              </div>
              <button
                type="button"
                onClick={() => updateSettings({ first_run_complete: false })}
                className="rounded-lg border border-sky-500/40 bg-sky-500/15 px-3 py-1.5 text-xs font-medium text-sky-200 hover:bg-sky-500/25"
              >
                Re-open First-Run Hardware &amp; Model Wizard
              </button>
            </div>
          </div>
        )}

        {nav === 'workspace' && (
          <>
            {/* Status / Preemption Banner */}
            {banner && (
              <div className="flex items-center justify-between border-b border-amber-500/30 bg-amber-500/10 px-4 py-2 text-xs text-amber-200">
                <span>{banner}</span>
                <button type="button" onClick={() => setBanner(null)} className="text-amber-300 hover:text-white">
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            )}

            {/* Inline Tier-2 Consequential Action Confirmation Gate */}
            {pendingConfirm && (
              <div className="m-4 rounded-xl border border-amber-400/50 bg-amber-950/30 p-4 shadow-lg">
                <div className="flex items-start justify-between gap-3">
                  <div className="flex items-start gap-2.5">
                    <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-amber-400" />
                    <div>
                      <div className="text-sm font-semibold text-amber-100">
                        Tier-2 Confirmation Required: {pendingConfirm.summary}
                      </div>
                      <div className="mt-0.5 text-xs text-amber-200/80">{pendingConfirm.reason}</div>
                      <pre className="mt-2 rounded bg-black/40 p-2 font-mono text-[11px] text-slate-300">
                        {pendingConfirm.action_json}
                      </pre>
                    </div>
                  </div>
                  <div className="flex shrink-0 gap-2">
                    <button
                      type="button"
                      onClick={async () => {
                        await api.resolveConfirmation(pendingConfirm.id, false);
                        setPendingConfirm(null);
                      }}
                      className="inline-flex items-center gap-1 rounded-lg border border-rose-500/40 bg-rose-500/20 px-3 py-1.5 text-xs font-semibold text-rose-200"
                    >
                      <X className="h-3.5 w-3.5" /> Deny
                    </button>
                    <button
                      type="button"
                      onClick={async () => {
                        await api.resolveConfirmation(pendingConfirm.id, true);
                        setPendingConfirm(null);
                      }}
                      className="inline-flex items-center gap-1 rounded-lg bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-slate-950"
                    >
                      <Check className="h-3.5 w-3.5" /> Go Ahead
                    </button>
                  </div>
                </div>
              </div>
            )}

            {/* Chat & Action Timeline Stream */}
            <div className="osd-scroll flex-1 space-y-4 p-5">
              {messages.length === 0 && !streamingText && (
                <div className="mx-auto mt-10 max-w-2xl text-center">
                  <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-2xl bg-gradient-to-br from-sky-400/20 to-indigo-500/20 ring-1 ring-sky-400/30">
                    {activeProject?.kind === 'pc_control' ? (
                      <Monitor className="h-6 w-6 text-sky-300" />
                    ) : (
                      <FolderOpen className="h-6 w-6 text-indigo-300" />
                    )}
                  </div>
                  <h2 className="mt-4 text-xl font-semibold text-white">
                    {activeProject?.kind === 'pc_control'
                      ? 'PC Control — Ready at the Speed of Thought'
                      : `Project Workspace: ${activeProject?.name}`}
                  </h2>
                  <p className="mt-1.5 text-sm text-slate-400">
                    Speak with <kbd className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-xs text-sky-300">Ctrl+Space</kbd> or type below. Move your mouse or tap <kbd className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-xs text-rose-300">Esc ×2</kbd> anytime to take control instantly.
                  </p>

                  <div className="mt-6 flex flex-wrap justify-center gap-2">
                    {[
                      'Open Notepad',
                      'Scroll down',
                      'Look at my screen and summarize what is open',
                      activeProject?.root_path
                        ? 'Inspect the files in this project and explain the architecture'
                        : 'Open File Explorer',
                    ].map((prompt) => (
                      <button
                        key={prompt}
                        type="button"
                        onClick={() => handleSend(prompt)}
                        className="rounded-xl border border-slate-800 bg-slate-900/70 px-3.5 py-2 text-xs text-slate-200 hover:border-sky-500/40 hover:bg-slate-800/80"
                      >
                        {prompt}
                      </button>
                    ))}
                  </div>
                </div>
              )}

              {messages.map((m) => (
                <MessageBubble key={m.id} message={m} />
              ))}

              {/* Active Streaming Assistant Output */}
              {(streamingText || streamingThinking || streamingActions.length > 0) && (
                <div className="rounded-2xl border border-sky-500/30 bg-[#0d1424] p-4">
                  <div className="mb-2 flex items-center gap-2 text-[11px] font-medium text-sky-300">
                    <Zap className="h-3.5 w-3.5 animate-pulse" />
                    OpenSkyDive Streaming ({settings.active_conductor_model})
                  </div>
                  {streamingThinking && (
                    <details open className="mb-2 rounded-lg border border-slate-800 bg-slate-950/60 p-2.5 text-xs text-slate-400">
                      <summary className="cursor-pointer font-medium text-slate-300">Reasoning Trace</summary>
                      <pre className="mt-1.5 whitespace-pre-wrap font-mono text-[11px]">{streamingThinking}</pre>
                    </details>
                  )}
                  {streamingActions.length > 0 && <ActionChips actions={streamingActions} />}
                  {streamingText && (
                    <div
                      className="osd-prose text-sm text-slate-200"
                      dangerouslySetInnerHTML={{ __html: marked.parse(streamingText) as string }}
                    />
                  )}
                </div>
              )}
              <div ref={chatEndRef} />
            </div>

            {/* Omnimodal Composer */}
            <div className="border-t border-slate-800/80 bg-[#0a0f1b] p-3.5">
              <div className="mx-auto max-w-4xl space-y-2">
                {/* Quick Reflex & Context Toggles */}
                <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
                  <div className="flex flex-wrap items-center gap-1.5">
                    <button
                      type="button"
                      onClick={() => setLiveScreenOn((v) => !v)}
                      className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 font-medium ${
                        liveScreenOn
                          ? 'border-sky-500/40 bg-sky-500/15 text-sky-200'
                          : 'border-slate-700 bg-slate-900 text-slate-400'
                      }`}
                    >
                      <Eye className="h-3 w-3" /> Live Screen: {liveScreenOn ? 'ON' : 'OFF'}
                    </button>

                    <button
                      type="button"
                      onClick={() =>
                        updateSettings({
                          voice: {
                            ...settings.voice,
                            wake_word_enabled: !settings.voice.wake_word_enabled,
                          },
                        })
                      }
                      className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 font-medium ${
                        settings.voice.wake_word_enabled
                          ? 'border-indigo-400/50 bg-indigo-500/20 text-indigo-200'
                          : 'border-slate-700 bg-slate-900 text-slate-400'
                      }`}
                    >
                      <Radio className="h-3 w-3" />
                      Wake Word: {settings.voice.wake_word_enabled ? `"${settings.voice.wake_word_phrase}"` : 'Off'}
                    </button>

                    <button
                      type="button"
                      onClick={handleCaptureNow}
                      className="rounded-full border border-slate-700 bg-slate-900 px-2.5 py-0.5 text-slate-300 hover:border-sky-500/40"
                    >
                      Snapshot UIA
                    </button>

                    <button
                      type="button"
                      onClick={() => api.overlayDrawDemo('Skydive Live Callout', 500, 300)}
                      className="rounded-full border border-slate-700 bg-slate-900 px-2.5 py-0.5 text-slate-300 hover:border-amber-500/40"
                    >
                      Test Overlay
                    </button>
                  </div>

                  {partialVoice && (
                    <span className="animate-pulse font-medium text-sky-300">🎤 {partialVoice}</span>
                  )}
                </div>

                {/* Input Row */}
                <div className="flex items-end gap-2 rounded-2xl border border-slate-700/80 bg-[#0d1424] p-2 focus-within:border-sky-400/70">
                  <button
                    type="button"
                    onClick={toggleMic}
                    title="Push-to-talk Voice (Hotkey: Ctrl+Space)"
                    className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-xl transition ${
                      micActive
                        ? 'bg-rose-500 text-white shadow shadow-rose-500/40'
                        : 'bg-slate-800 text-slate-300 hover:bg-slate-700'
                    }`}
                  >
                    {micActive ? <MicOff className="h-4 w-4" /> : <Mic className="h-4 w-4" />}
                  </button>

                  <textarea
                    rows={1}
                    value={input}
                    onChange={(e) => setInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' && !e.shiftKey) {
                        e.preventDefault();
                        handleSend();
                      }
                    }}
                    placeholder={
                      activeProject?.kind === 'pc_control'
                        ? 'Tell OpenSkyDive what to do on your PC (or click Mic / press Ctrl+Space)...'
                        : `Ask OpenSkyDive to edit, run, or control ${activeProject?.name}...`
                    }
                    className="max-h-36 min-h-[36px] flex-1 resize-none bg-transparent px-2 py-1.5 text-sm text-white placeholder:text-slate-500 outline-none"
                  />

                  <button
                    type="button"
                    onClick={() => handleSend()}
                    disabled={!input.trim() || conductorState === 'acting'}
                    className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-sky-500 text-slate-950 transition hover:bg-sky-400 disabled:opacity-40"
                  >
                    <Send className="h-4 w-4" />
                  </button>
                </div>
              </div>
            </div>
          </>
        )}
      </main>

      {/* RIGHT INSPECTOR PANEL (File Editor/Artifact + Live Vision + Telemetry) */}
      {rightOpen && (
        <aside className="flex w-[360px] min-h-0 flex-col border-l border-slate-800/80 bg-[#0a0f1b]">
          <div className="flex border-b border-slate-800/70 px-2 pt-2">
            {[
              { id: 'vision', label: 'Live Screen', icon: Eye },
              { id: 'editor', label: 'File / Artifact', icon: FileCode2 },
              { id: 'telemetry', label: 'Telemetry', icon: Layers },
            ].map((t) => {
              const Icon = t.icon;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => setRightTab(t.id as any)}
                  className={`flex flex-1 items-center justify-center gap-1.5 border-b-2 py-2 text-[11px] font-medium transition ${
                    rightTab === t.id
                      ? 'border-sky-400 text-sky-300'
                      : 'border-transparent text-slate-400 hover:text-slate-200'
                  }`}
                >
                  <Icon className="h-3.5 w-3.5" />
                  {t.label}
                </button>
              );
            })}
          </div>

          <div className="min-h-0 flex-1">
            {rightTab === 'vision' && (
              <PerceptionPanel digest={digest} previewJpeg={previewJpeg} onCapture={handleCaptureNow} />
            )}

            {rightTab === 'editor' && (
              <div className="flex h-full flex-col p-3">
                {openFilePath ? (
                  <>
                    <div className="mb-2 flex items-center justify-between gap-2">
                      <span className="truncate font-mono text-[11px] text-sky-300" title={openFilePath}>
                        {openFilePath.split(/[\\/]/).pop()}
                      </span>
                      <button
                        type="button"
                        disabled={!fileDirty}
                        onClick={async () => {
                          await api.writeProjectFile(openFilePath, openFileContent);
                          setFileDirty(false);
                          setBanner(`Saved ${openFilePath}`);
                        }}
                        className="rounded-md bg-sky-500 px-2.5 py-1 text-[11px] font-semibold text-slate-950 disabled:opacity-40"
                      >
                        Save
                      </button>
                    </div>
                    <textarea
                      value={openFileContent}
                      onChange={(e) => {
                        setOpenFileContent(e.target.value);
                        setFileDirty(true);
                      }}
                      className="osd-scroll flex-1 resize-none rounded-xl border border-slate-800 bg-slate-950 p-3 font-mono text-xs text-slate-200 outline-none focus:border-sky-500/50"
                    />
                  </>
                ) : (
                  <div className="flex h-full items-center justify-center p-6 text-center text-xs text-slate-500">
                    Open a project folder from the left sidebar and click any file to view or edit it live.
                  </div>
                )}
              </div>
            )}

            {rightTab === 'telemetry' && (
              <div className="osd-scroll h-full space-y-3 p-4 text-xs">
                <div className="rounded-xl border border-slate-800 bg-slate-900/60 p-3.5 space-y-2">
                  <div className="flex items-center gap-2 font-semibold text-white">
                    <ShieldCheck className="h-4 w-4 text-emerald-400" />
                    Real-Time Telemetry &amp; Safety
                  </div>
                  <div className="flex justify-between">
                    <span className="text-slate-400">Conductor State</span>
                    <span className="font-mono capitalize text-sky-300">{telemetry?.conductor_state ?? 'idle'}</span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-slate-400">Physical Override Latency</span>
                    <span className="font-mono text-emerald-300">
                      {telemetry?.last_override_ms != null ? `${telemetry.last_override_ms} ms` : '< 10 ms ready'}
                    </span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-slate-400">Last Reflex Fast Path</span>
                    <span className="font-mono text-sky-300">
                      {telemetry?.last_reflex_ms != null ? `${telemetry.last_reflex_ms} ms` : '—'}
                    </span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-slate-400">Last First Action</span>
                    <span className="font-mono text-indigo-300">
                      {telemetry?.last_first_action_ms != null ? `${telemetry.last_first_action_ms} ms` : '—'}
                    </span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-slate-400">Frames Captured / Emitted</span>
                    <span className="font-mono text-slate-200">
                      {telemetry?.frames_captured ?? 0} / {telemetry?.frames_emitted ?? 0}
                    </span>
                  </div>
                  <div className="flex justify-between">
                    <span className="text-slate-400">Media Retention</span>
                    <span className="font-medium text-emerald-300">RAM-only (0 disk writes)</span>
                  </div>
                </div>
              </div>
            )}
          </div>
        </aside>
      )}
    </div>
  );
}

function ActionChips({ actions }: { actions: ActionTimelineEntry[] }) {
  return (
    <div className="mb-2.5 flex flex-wrap gap-1.5">
      {actions.map((a) => (
        <div
          key={a.id}
          title={a.detail ?? a.summary}
          className={`inline-flex items-center gap-1.5 rounded-lg border px-2 py-1 text-[11px] ${
            a.status === 'ok'
              ? 'border-emerald-500/25 bg-emerald-500/10 text-emerald-200'
              : a.status === 'blocked' || a.status === 'denied'
                ? 'border-amber-500/35 bg-amber-500/15 text-amber-200'
                : 'border-rose-500/35 bg-rose-500/15 text-rose-200'
          }`}
        >
          <span className="font-mono text-[10px] opacity-75">{a.channel}</span>
          <span className="font-medium">{a.summary}</span>
          <span className="font-mono text-[10px] opacity-70">{a.latency_ms}ms</span>
        </div>
      ))}
    </div>
  );
}

function MessageBubble({ message }: { message: ChatMessage }) {
  const [showThink, setShowThink] = useState(false);
  const isUser = message.role === 'user';

  return (
    <div className={`flex ${isUser ? 'justify-end' : 'justify-start'}`}>
      <div
        className={`max-w-[85%] rounded-2xl px-4 py-3 ${
          isUser
            ? 'bg-gradient-to-br from-sky-500/25 to-indigo-500/25 text-white ring-1 ring-sky-400/30'
            : 'border border-slate-800/90 bg-[#0d1424] text-slate-200'
        }`}
      >
        {!isUser && message.model_id && (
          <div className="mb-1.5 flex items-center justify-between gap-3 text-[10px] text-slate-400">
            <span className="font-mono text-sky-300/90">{message.model_id}</span>
            {message.thinking && (
              <button
                type="button"
                onClick={() => setShowThink((s) => !s)}
                className="inline-flex items-center gap-0.5 text-slate-400 hover:text-slate-200"
              >
                {showThink ? <ChevronDown className="h-3 w-3" /> : <ChevronRight className="h-3 w-3" />}
                Thinking
              </button>
            )}
          </div>
        )}

        {showThink && message.thinking && (
          <pre className="mb-2 whitespace-pre-wrap rounded-lg bg-slate-950/80 p-2.5 font-mono text-[11px] text-slate-400">
            {message.thinking}
          </pre>
        )}

        {message.actions && message.actions.length > 0 && <ActionChips actions={message.actions} />}

        <div
          className="osd-prose text-sm"
          dangerouslySetInnerHTML={{ __html: marked.parse(message.content || '') as string }}
        />
      </div>
    </div>
  );
}
