import React, { useState } from 'react';
import {
  Cpu,
  Download,
  Sparkles,
  ShieldCheck,
  Mic,
  Keyboard,
  Cloud,
  CheckCircle2,
  Loader2,
  ArrowRight,
  HardDrive,
} from 'lucide-react';
import {
  api,
  type AppSettings,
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
  settings: AppSettings;
  downloads: Record<string, DownloadProgress>;
  onComplete: (updated: AppSettings) => void;
  onRefreshRegistry: () => Promise<void>;
}

export const FirstRunWizard: React.FC<Props> = ({
  hardware,
  presets,
  models,
  engineReady,
  settings,
  downloads,
  onComplete,
  onRefreshRegistry,
}) => {
  const recommended = hardware?.recommended_preset ?? 'compact';
  const [selectedPreset, setSelectedPreset] = useState(recommended);
  const [wakeWord, setWakeWord] = useState(settings.voice.wake_word_enabled);
  const [busy, setBusy] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [cloudProvider, setCloudProvider] = useState<'gemini' | 'openai' | 'anthropic' | 'openrouter'>('gemini');
  const [cloudKey, setCloudKey] = useState('');

  const presetObj = presets.find((p) => p.id === selectedPreset) ?? presets[0];
  const targetModel = models.find((m) => m.id === presetObj?.conductor_model);

  const handleDownloadPreset = async () => {
    if (!presetObj) return;
    setBusy(true);
    setStatusMsg('Downloading local llama.cpp Vulkan engine...');
    try {
      if (!engineReady) {
        await api.downloadEngine();
      }
      if (targetModel && targetModel.provider === 'llama_sidecar' && !targetModel.downloaded) {
        setStatusMsg(`Downloading ${targetModel.name} (${targetModel.size_gb} GB)...`);
        await api.downloadModel(targetModel.id);
      }
      await onRefreshRegistry();
      if (targetModel && targetModel.provider === 'llama_sidecar') {
        setStatusMsg(`Starting local server with ${targetModel.name}...`);
        try {
          await api.startLocalSidecar(targetModel.id);
        } catch {}
      }
      const next: AppSettings = {
        ...settings,
        first_run_complete: true,
        active_preset: presetObj.id,
        active_conductor_model: presetObj.conductor_model,
        active_hands_model: presetObj.hands_model,
        active_provider: targetModel?.provider ?? 'llama_sidecar',
        execution_mode: presetObj.execution_mode,
        sandbox_enabled: false,
        voice: {
          ...settings.voice,
          hotkey: 'Ctrl+Space',
          wake_word_enabled: wakeWord,
        },
      };
      await api.saveSettings(next);
      onComplete(next);
    } catch (e: any) {
      setStatusMsg(`Download error: ${String(e)}`);
    } finally {
      setBusy(false);
    }
  };

  const handleUseCloudOrSkip = async (useCloud: boolean) => {
    setBusy(true);
    try {
      let activeProvider = settings.active_provider;
      let activeModel = presetObj?.conductor_model ?? settings.active_conductor_model;
      if (useCloud && cloudKey.trim()) {
        await api.setApiKey(cloudProvider, cloudKey.trim());
        activeProvider = cloudProvider;
        activeModel =
          cloudProvider === 'gemini'
            ? 'gemini-2.5-flash'
            : cloudProvider === 'openai'
              ? 'gpt-5.4'
              : cloudProvider === 'anthropic'
                ? 'claude-sonnet-4-6'
                : 'google/gemini-2.5-flash';
      }
      const next: AppSettings = {
        ...settings,
        first_run_complete: true,
        active_preset: selectedPreset,
        active_provider: activeProvider,
        active_conductor_model: activeModel,
        sandbox_enabled: false,
        voice: {
          ...settings.voice,
          hotkey: 'Ctrl+Space',
          wake_word_enabled: wakeWord,
        },
      };
      await api.saveSettings(next);
      onComplete(next);
    } finally {
      setBusy(false);
    }
  };

  const activeDownloads = Object.values(downloads);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[#050811]/90 p-6 backdrop-blur-xl">
      <div className="osd-scroll max-h-[92dvb] w-full max-w-3xl rounded-2xl border border-sky-500/25 bg-[#0c1220] p-7 shadow-2xl shadow-sky-950/50">
        <div className="flex items-start justify-between gap-4">
          <div>
            <div className="inline-flex items-center gap-2 rounded-full border border-sky-400/30 bg-sky-500/10 px-3 py-1 text-xs font-medium text-sky-300">
              <Sparkles className="h-3.5 w-3.5" />
              OpenSkyDive First-Run Setup
            </div>
            <h1 className="mt-3 text-2xl font-semibold tracking-tight text-white">
              Real-Time Computer Use &amp; Project Studio
            </h1>
            <p className="mt-1 text-sm text-slate-400">
              Models download on demand for your hardware — never bloated into the installer. Direct native PC &amp;
              project control (no sandbox) with instant mouse takeover and Double-Esc kill switch.
            </p>
          </div>
        </div>

        {/* Detected Hardware Banner */}
        {hardware && (
          <div className="mt-5 grid grid-cols-1 gap-3 rounded-xl border border-slate-700/60 bg-slate-900/60 p-4 sm:grid-cols-3">
            <div className="flex items-center gap-3">
              <Cpu className="h-5 w-5 text-sky-400 shrink-0" />
              <div className="min-w-0">
                <div className="text-[11px] uppercase tracking-wider text-slate-400">GPU / VRAM</div>
                <div className="truncate text-sm font-medium text-slate-100">{hardware.gpu_name}</div>
                <div className="text-xs text-sky-300">{hardware.gpu_vram_gb.toFixed(1)} GB VRAM</div>
              </div>
            </div>
            <div className="flex items-center gap-3">
              <HardDrive className="h-5 w-5 text-indigo-400 shrink-0" />
              <div className="min-w-0">
                <div className="text-[11px] uppercase tracking-wider text-slate-400">Memory &amp; CPU</div>
                <div className="truncate text-sm font-medium text-slate-100">
                  {hardware.total_ram_gb.toFixed(1)} GB RAM
                </div>
                <div className="text-xs text-slate-400">{hardware.cpu_cores} logical cores</div>
              </div>
            </div>
            <div className="flex items-center gap-3">
              <ShieldCheck className="h-5 w-5 text-emerald-400 shrink-0" />
              <div className="min-w-0">
                <div className="text-[11px] uppercase tracking-wider text-slate-400">Recommended Tier</div>
                <div className="text-sm font-semibold capitalize text-emerald-300">
                  {hardware.recommended_preset}
                </div>
                <div className="text-xs text-slate-400">Auto-tuned for your rig</div>
              </div>
            </div>
          </div>
        )}

        {/* Preset Picker */}
        <div className="mt-5">
          <div className="mb-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
            1. Choose Local or Cloud Preset
          </div>
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {presets.map((p) => {
              const isRec = p.id === recommended;
              const active = p.id === selectedPreset;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => setSelectedPreset(p.id)}
                  className={`rounded-xl border p-3.5 text-left transition ${
                    active
                      ? 'border-sky-400 bg-sky-500/12 ring-1 ring-sky-400/50'
                      : 'border-slate-800 bg-slate-900/50 hover:border-slate-700'
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-sm font-semibold text-white">{p.name}</span>
                    {isRec && (
                      <span className="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10px] font-semibold text-emerald-300">
                        Recommended
                      </span>
                    )}
                  </div>
                  <p className="mt-1 text-xs text-slate-400">{p.description}</p>
                  <div className="mt-2 font-mono text-[11px] text-sky-300/90">
                    Conductor: {p.conductor_model}
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* Voice Activation Settings */}
        <div className="mt-5 grid grid-cols-1 gap-3 rounded-xl border border-slate-800 bg-slate-900/50 p-4 sm:grid-cols-2">
          <div className="flex items-start gap-3">
            <Keyboard className="mt-0.5 h-4 w-4 text-sky-400 shrink-0" />
            <div>
              <div className="text-sm font-medium text-white">Default Hotkey: Ctrl + Space</div>
              <div className="text-xs text-slate-400">
                Summons the floating Skydive HUD &amp; starts voice listening anywhere on your PC.
              </div>
            </div>
          </div>
          <label className="flex cursor-pointer items-start gap-3">
            <input
              type="checkbox"
              checked={wakeWord}
              onChange={(e) => setWakeWord(e.target.checked)}
              className="mt-1 h-4 w-4 accent-sky-500"
            />
            <div>
              <div className="flex items-center gap-1.5 text-sm font-medium text-white">
                <Mic className="h-3.5 w-3.5 text-indigo-400" />
                Enable Wake Word (“Hey Skydive”)
              </div>
              <div className="text-xs text-slate-400">
                Off by default. Toggle anytime in the HUD or Settings for hands-free voice control.
              </div>
            </div>
          </label>
        </div>

        {/* Optional Frontier API Key Quick Connect */}
        <div className="mt-4 rounded-xl border border-slate-800 bg-slate-900/40 p-4">
          <div className="flex items-center gap-2 text-xs font-semibold uppercase tracking-wider text-slate-400">
            <Cloud className="h-3.5 w-3.5 text-sky-400" />
            Optional: Connect a Frontier Cloud API Key (stored in Windows Credential Manager)
          </div>
          <div className="mt-2.5 flex flex-wrap gap-2">
            <select
              value={cloudProvider}
              onChange={(e) => setCloudProvider(e.target.value as any)}
              className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-slate-100"
            >
              <option value="gemini">Google Gemini (3.8 Live / 2.5 Flash)</option>
              <option value="openai">OpenAI (GPT-5.4 / Realtime)</option>
              <option value="anthropic">Anthropic (Claude Sonnet 4.6)</option>
              <option value="openrouter">OpenRouter (Any Model)</option>
            </select>
            <input
              type="password"
              value={cloudKey}
              onChange={(e) => setCloudKey(e.target.value)}
              placeholder="Paste API key (optional)..."
              className="min-w-0 flex-1 rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-xs text-white placeholder:text-slate-500"
            />
          </div>
        </div>

        {/* Active Download Progress */}
        {(statusMsg || activeDownloads.length > 0) && (
          <div className="mt-4 space-y-2 rounded-xl border border-sky-500/30 bg-sky-950/20 p-3.5">
            {statusMsg && (
              <div className="flex items-center gap-2 text-xs font-medium text-sky-200">
                {busy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : <CheckCircle2 className="h-3.5 w-3.5" />}
                {statusMsg}
              </div>
            )}
            {activeDownloads.map((d) => (
              <div key={d.task_id} className="space-y-1">
                <div className="flex justify-between text-[11px] text-slate-300">
                  <span>{d.label}</span>
                  <span>
                    {(d.downloaded_bytes / 1048576).toFixed(1)} MB
                    {d.total_bytes > 0 ? ` / ${(d.total_bytes / 1048576).toFixed(1)} MB` : ''} ({d.percent.toFixed(0)}%)
                  </span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-800">
                  <div
                    className="h-full rounded-full bg-gradient-to-r from-sky-400 to-indigo-400 transition-all"
                    style={{ width: `${Math.max(4, d.percent)}%` }}
                  />
                </div>
              </div>
            ))}
          </div>
        )}

        {/* Footer Actions */}
        <div className="mt-6 flex flex-wrap items-center justify-between gap-3">
          <button
            type="button"
            disabled={busy}
            onClick={() => handleUseCloudOrSkip(Boolean(cloudKey.trim()))}
            className="inline-flex items-center gap-2 rounded-xl border border-slate-700 bg-slate-900 px-4 py-2.5 text-xs font-medium text-slate-200 hover:bg-slate-800 disabled:opacity-50"
          >
            {cloudKey.trim() ? 'Save API Key & Enter Studio' : 'Enter Studio Now (Download Later)'}
            <ArrowRight className="h-3.5 w-3.5" />
          </button>

          {targetModel?.provider === 'llama_sidecar' && (
            <button
              type="button"
              disabled={busy}
              onClick={handleDownloadPreset}
              className="inline-flex items-center gap-2 rounded-xl bg-gradient-to-r from-sky-500 to-indigo-500 px-5 py-2.5 text-xs font-semibold text-white shadow-lg shadow-sky-500/25 hover:brightness-110 disabled:opacity-50"
            >
              {busy ? <Loader2 className="h-4 w-4 animate-spin" /> : <Download className="h-4 w-4" />}
              Download Local Engine &amp; {targetModel.id} ({targetModel.size_gb} GB)
            </button>
          )}
        </div>
      </div>
    </div>
  );
};
