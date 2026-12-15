import React, { useEffect, useState } from 'react';
import {
  Cpu,
  Download,
  Play,
  Square,
  RefreshCw,
  KeyRound,
  CheckCircle2,
  Server,
  Sparkles,
  Loader2,
} from 'lucide-react';
import {
  api,
  type AppSettings,
  type DiscoveredEndpoint,
  type DownloadProgress,
  type HardwareProfile,
  type ModelEntry,
  type ModelPreset,
} from '../lib/api';

interface Props {
  hardware: HardwareProfile | null;
  presets: ModelPreset[];
  models: ModelEntry[];
  engineReady: boolean;
  sidecarRunning: boolean;
  settings: AppSettings;
  downloads: Record<string, DownloadProgress>;
  onSettingsChange: (s: AppSettings) => void;
  onRefresh: () => Promise<void>;
}

const CLOUD_PROVIDERS = [
  { id: 'gemini', name: 'Google Gemini (3.8 Live & 2.5 Flash)', defaultModel: 'gemini-2.5-flash' },
  { id: 'openai', name: 'OpenAI (GPT-5.4 / Realtime)', defaultModel: 'gpt-5.4' },
  { id: 'anthropic', name: 'Anthropic (Claude Sonnet 4.6)', defaultModel: 'claude-sonnet-4-6' },
  { id: 'openrouter', name: 'OpenRouter (Universal Cloud)', defaultModel: 'google/gemini-2.5-flash' },
  { id: 'groq', name: 'Groq (Sub-100ms Inference)', defaultModel: 'llama-3.3-70b-versatile' },
];

export const ModelsPanel: React.FC<Props> = ({
  hardware,
  presets,
  models,
  engineReady,
  sidecarRunning,
  settings,
  downloads,
  onSettingsChange,
  onRefresh,
}) => {
  const [discovered, setDiscovered] = useState<DiscoveredEndpoint[]>([]);
  const [scanning, setScanning] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [toast, setToast] = useState<string | null>(null);
  const [keyInputs, setKeyInputs] = useState<Record<string, string>>({});
  const [keySaved, setKeySaved] = useState<Record<string, boolean>>({});

  const scanLocal = async () => {
    setScanning(true);
    try {
      const eps = await api.discoverLocalModels();
      setDiscovered(eps);
    } finally {
      setScanning(false);
    }
  };

  useEffect(() => {
    scanLocal();
    Promise.all(
      CLOUD_PROVIDERS.map(async (p) => [p.id, await api.hasApiKey(p.id)] as const),
    ).then((pairs) => setKeySaved(Object.fromEntries(pairs)));
  }, []);

  const handleDownloadEngine = async () => {
    setBusyId('engine');
    setToast(null);
    try {
      await api.downloadEngine();
      await onRefresh();
      setToast('llama-server Vulkan engine is ready.');
    } catch (e: any) {
      setToast(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleDownloadModel = async (m: ModelEntry) => {
    setBusyId(m.id);
    setToast(null);
    try {
      await api.downloadModel(m.id);
      await onRefresh();
      setToast(`Downloaded ${m.name}`);
    } catch (e: any) {
      setToast(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleActivateModel = async (m: ModelEntry) => {
    setBusyId(m.id);
    setToast(null);
    try {
      if (m.provider === 'llama_sidecar') {
        if (!engineReady) await api.downloadEngine();
        if (!m.downloaded) await api.downloadModel(m.id);
        await api.startLocalSidecar(m.id);
      }
      const next: AppSettings = {
        ...settings,
        active_provider: m.provider,
        active_conductor_model: m.id,
      };
      await api.saveSettings(next);
      onSettingsChange(next);
      await onRefresh();
      setToast(`Active model switched to ${m.name}`);
    } catch (e: any) {
      setToast(String(e));
    } finally {
      setBusyId(null);
    }
  };

  const handleSaveKey = async (providerId: string) => {
    const val = keyInputs[providerId] ?? '';
    await api.setApiKey(providerId, val);
    setKeySaved((prev) => ({ ...prev, [providerId]: val.trim().length > 0 }));
    setKeyInputs((prev) => ({ ...prev, [providerId]: '' }));
    setToast(`Saved ${providerId} API key in Windows Credential Manager.`);
  };

  const activeDownloads = Object.values(downloads).filter((d) => d.status !== 'done');

  return (
    <div className="osd-scroll h-full space-y-6 p-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h2 className="text-lg font-semibold text-white">Model Registry &amp; Local Engine</h2>
          <p className="text-xs text-slate-400">
            Hot-swap between on-device GGUF models, LM Studio/Ollama, and frontier cloud APIs mid-session.
          </p>
        </div>
        <div className="flex items-center gap-2">
          {!engineReady ? (
            <button
              type="button"
              onClick={handleDownloadEngine}
              disabled={busyId === 'engine'}
              className="inline-flex items-center gap-1.5 rounded-lg bg-sky-500 px-3 py-1.5 text-xs font-semibold text-slate-950 hover:bg-sky-400 disabled:opacity-50"
            >
              {busyId === 'engine' ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <Download className="h-3.5 w-3.5" />}
              Download llama-server (Vulkan)
            </button>
          ) : sidecarRunning ? (
            <button
              type="button"
              onClick={async () => {
                await api.stopLocalSidecar();
                await onRefresh();
              }}
              className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/40 bg-rose-500/15 px-3 py-1.5 text-xs font-medium text-rose-200"
            >
              <Square className="h-3 w-3" /> Stop Local Sidecar
            </button>
          ) : (
            <span className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/10 px-3 py-1.5 text-xs text-emerald-300">
              <CheckCircle2 className="h-3.5 w-3.5" /> llama-server Ready
            </span>
          )}
          <button
            type="button"
            onClick={scanLocal}
            className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-900 px-3 py-1.5 text-xs text-slate-200 hover:bg-slate-800"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${scanning ? 'animate-spin' : ''}`} />
            Scan Local Ports
          </button>
        </div>
      </div>

      {toast && (
        <div className="rounded-xl border border-sky-500/30 bg-sky-500/10 px-4 py-2.5 text-xs text-sky-200">
          {toast}
        </div>
      )}

      {activeDownloads.length > 0 && (
        <div className="space-y-2 rounded-xl border border-sky-500/30 bg-slate-900/80 p-4">
          {activeDownloads.map((d) => (
            <div key={d.task_id} className="space-y-1">
              <div className="flex justify-between text-xs text-slate-200">
                <span>{d.label}</span>
                <span>{d.percent.toFixed(1)}%</span>
              </div>
              <div className="h-2 w-full overflow-hidden rounded-full bg-slate-800">
                <div className="h-full bg-sky-400 transition-all" style={{ width: `${d.percent}%` }} />
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Hardware & Local Auto-Discovery */}
      <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-4">
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
            <Cpu className="h-3.5 w-3.5 text-sky-400" /> Hardware Profile
          </div>
          {hardware && (
            <div className="mt-2.5 space-y-1 text-xs text-slate-300">
              <div>
                <span className="text-slate-500">GPU:</span> {hardware.gpu_name} ({hardware.gpu_vram_gb} GB VRAM)
              </div>
              <div>
                <span className="text-slate-500">RAM / CPU:</span> {hardware.total_ram_gb} GB · {hardware.cpu_brand}
              </div>
              <div>
                <span className="text-slate-500">Auto-Recommended Preset:</span>{' '}
                <span className="font-semibold text-emerald-300">{hardware.recommended_preset}</span>
              </div>
            </div>
          )}
        </div>

        <div className="rounded-xl border border-slate-800 bg-slate-900/50 p-4">
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
            <Server className="h-3.5 w-3.5 text-indigo-400" /> Auto-Discovered Local Engines
          </div>
          <div className="mt-2.5 space-y-1.5">
            {discovered.map((ep) => (
              <div key={ep.provider} className="flex items-center justify-between text-xs">
                <div className="flex items-center gap-2">
                  <span
                    className={`h-2 w-2 rounded-full ${ep.online ? 'bg-emerald-400' : 'bg-slate-600'}`}
                  />
                  <span className="font-medium text-slate-200">{ep.provider}</span>
                  <span className="font-mono text-[11px] text-slate-500">{ep.base_url}</span>
                </div>
                {ep.online && ep.models.length > 0 && (
                  <button
                    type="button"
                    onClick={async () => {
                      const next = {
                        ...settings,
                        active_provider: ep.provider,
                        active_conductor_model: ep.models[0],
                      };
                      await api.saveSettings(next);
                      onSettingsChange(next);
                      setToast(`Connected to ${ep.provider} (${ep.models[0]})`);
                    }}
                    className="rounded-md bg-emerald-500/20 px-2 py-0.5 text-[11px] font-medium text-emerald-300 hover:bg-emerald-500/30"
                  >
                    Use {ep.models[0]}
                  </button>
                )}
              </div>
            ))}
          </div>
        </div>
      </div>

      {/* On-Device GGUF Models */}
      <div>
        <div className="mb-2.5 flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
          <Sparkles className="h-3.5 w-3.5 text-sky-400" /> Local On-Device Models (GGUF via Hugging Face)
        </div>
        <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
          {models
            .filter((m) => m.provider === 'llama_sidecar')
            .map((m) => {
              const isActive =
                settings.active_provider === 'llama_sidecar' && settings.active_conductor_model === m.id;
              const fitsVram = !hardware || m.vram_gb <= hardware.gpu_vram_gb + 1.0;
              return (
                <div
                  key={m.id}
                  className={`rounded-xl border p-4 ${
                    isActive
                      ? 'border-sky-400/70 bg-sky-500/10'
                      : 'border-slate-800 bg-slate-900/50'
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div>
                      <div className="text-sm font-semibold text-white">{m.name}</div>
                      <div className="mt-0.5 flex flex-wrap gap-1.5 text-[11px] text-slate-400">
                        <span>{m.size_gb} GB disk</span>
                        <span>·</span>
                        <span className={fitsVram ? 'text-emerald-300' : 'text-amber-300'}>
                          ~{m.vram_gb} GB VRAM
                        </span>
                        <span>·</span>
                        <span>{m.license}</span>
                      </div>
                    </div>
                    <div className="flex gap-1">
                      {m.vision && (
                        <span className="rounded bg-sky-500/15 px-1.5 py-0.5 text-[10px] text-sky-300">Vision</span>
                      )}
                      {m.audio_in && (
                        <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 text-[10px] text-indigo-300">
                          Audio
                        </span>
                      )}
                    </div>
                  </div>
                  <div className="mt-3 flex items-center justify-between gap-2">
                    <div className="text-[11px] text-slate-500">Roles: {m.roles.join(', ')}</div>
                    <div className="flex items-center gap-2">
                      {!m.downloaded ? (
                        <button
                          type="button"
                          disabled={busyId === m.id}
                          onClick={() => handleDownloadModel(m)}
                          className="inline-flex items-center gap-1 rounded-lg border border-sky-500/40 bg-sky-500/15 px-2.5 py-1 text-xs font-medium text-sky-200 hover:bg-sky-500/25 disabled:opacity-50"
                        >
                          {busyId === m.id ? (
                            <Loader2 className="h-3 w-3 animate-spin" />
                          ) : (
                            <Download className="h-3 w-3" />
                          )}
                          Download
                        </button>
                      ) : (
                        <button
                          type="button"
                          disabled={busyId === m.id}
                          onClick={() => handleActivateModel(m)}
                          className="inline-flex items-center gap-1 rounded-lg bg-emerald-500/20 px-2.5 py-1 text-xs font-semibold text-emerald-200 hover:bg-emerald-500/30"
                        >
                          <Play className="h-3 w-3" />
                          {isActive ? 'Active' : 'Load & Use'}
                        </button>
                      )}
                    </div>
                  </div>
                </div>
              );
            })}
        </div>
      </div>

      {/* Frontier Cloud API Vault */}
      <div>
        <div className="mb-2.5 flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
          <KeyRound className="h-3.5 w-3.5 text-amber-400" /> Frontier Cloud APIs (OS Keychain Encrypted)
        </div>
        <div className="space-y-2.5">
          {CLOUD_PROVIDERS.map((p) => {
            const isActive = settings.active_provider === p.id;
            return (
              <div
                key={p.id}
                className={`flex flex-wrap items-center gap-3 rounded-xl border p-3.5 ${
                  isActive ? 'border-sky-400/70 bg-sky-500/10' : 'border-slate-800 bg-slate-900/50'
                }`}
              >
                <div className="min-w-[200px] flex-1">
                  <div className="flex items-center gap-2 text-sm font-medium text-white">
                    {p.name}
                    {keySaved[p.id] && (
                      <span className="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] text-emerald-300">
                        Key Stored
                      </span>
                    )}
                  </div>
                  <div className="text-[11px] text-slate-400">Default model: {p.defaultModel}</div>
                </div>
                <input
                  type="password"
                  value={keyInputs[p.id] ?? ''}
                  onChange={(e) => setKeyInputs((prev) => ({ ...prev, [p.id]: e.target.value }))}
                  placeholder={keySaved[p.id] ? '•••••••• (update key)' : 'Enter API key...'}
                  className="w-56 rounded-lg border border-slate-700 bg-slate-950 px-2.5 py-1.5 text-xs text-white"
                />
                <button
                  type="button"
                  onClick={() => handleSaveKey(p.id)}
                  className="rounded-lg border border-slate-700 bg-slate-800 px-3 py-1.5 text-xs text-slate-200 hover:bg-slate-700"
                >
                  Save Key
                </button>
                <button
                  type="button"
                  onClick={async () => {
                    const next = {
                      ...settings,
                      active_provider: p.id,
                      active_conductor_model: p.defaultModel,
                    };
                    await api.saveSettings(next);
                    onSettingsChange(next);
                    setToast(`Switched active provider to ${p.name}`);
                  }}
                  className="rounded-lg bg-sky-500/20 px-3 py-1.5 text-xs font-semibold text-sky-200 hover:bg-sky-500/30"
                >
                  {isActive ? 'Active' : 'Use'}
                </button>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
};
