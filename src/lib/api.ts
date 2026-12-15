import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type InteractionMode = 'drive' | 'co_work' | 'teach' | 'watch' | 'record';
export type CursorSpeed = 'teach' | 'normal' | 'fast' | 'fastest';
export type ExecutionMode = 'realtime_omni' | 'streaming_vlm' | 'dual_brain' | 'tri_brain';
export type ConductorState = 'idle' | 'listening' | 'acting' | 'await_confirm' | 'yielded' | 'killed';
export type SafetyTier = 'T0' | 'T1' | 'T2' | 'T3';

export interface WorkspaceProject {
  id: string;
  name: string;
  root_path: string | null;
  kind: 'pc_control' | 'project';
  last_opened: string;
  pinned: boolean;
}

export interface ProjectFileEntry {
  name: string;
  path: string;
  is_dir: boolean;
  size_bytes: number;
}

export interface ChatThread {
  id: string;
  project_id: string;
  title: string;
  active_leaf_id: string | null;
  live_screen_enabled: boolean;
  created_at: string;
  updated_at: string;
}

export interface ActionTimelineEntry {
  id: string;
  timestamp_ms: number;
  action_name: string;
  summary: string;
  channel: string;
  tier: SafetyTier;
  latency_ms: number;
  status: string;
  detail: string | null;
}

export interface ChatMessage {
  id: string;
  thread_id: string;
  parent_id: string | null;
  role: 'user' | 'assistant' | 'system' | 'tool';
  content: string;
  thinking: string | null;
  model_id: string | null;
  attachments: string[];
  actions: ActionTimelineEntry[];
  created_at: string;
}

export interface HardwareProfile {
  os: string;
  cpu_brand: string;
  cpu_cores: number;
  total_ram_gb: number;
  gpu_name: string;
  gpu_vram_gb: number;
  recommended_preset: string;
}

export interface ModelPreset {
  id: string;
  name: string;
  description: string;
  min_vram_gb: number;
  max_vram_gb: number;
  min_ram_gb: number;
  conductor_model: string;
  hands_model: string;
  watcher_model: string;
  execution_mode: ExecutionMode;
}

export interface ModelEntry {
  id: string;
  name: string;
  family: string;
  provider: string;
  roles: string[];
  license: string;
  vram_gb: number;
  size_gb: number;
  vision: boolean;
  tools: boolean;
  audio_in: boolean;
  realtime: boolean;
  coord_fmt: string;
  hf_repo?: string;
  gguf_file?: string;
  mmproj_file?: string;
  downloaded: boolean;
  local_path?: string;
}

export interface DownloadProgress {
  task_id: string;
  label: string;
  downloaded_bytes: number;
  total_bytes: number;
  percent: number;
  status: string;
  error?: string;
}

export interface DiscoveredEndpoint {
  provider: string;
  base_url: string;
  online: boolean;
  models: string[];
}

export interface VoiceSettings {
  hotkey: string;
  wake_word_enabled: boolean;
  wake_word_phrase: string;
  tts_enabled: boolean;
  barge_in_enabled: boolean;
  speculative_exec_enabled: boolean;
}

export interface HudTheme {
  caption_size: string;
  opacity: number;
  accent_color: string;
}

export interface AppSettings {
  first_run_complete: boolean;
  active_preset: string;
  active_conductor_model: string;
  active_hands_model: string;
  active_provider: string;
  execution_mode: ExecutionMode;
  interaction_mode: InteractionMode;
  cursor_speed: CursorSpeed;
  local_only: boolean;
  sandbox_enabled: boolean;
  sensitive_apps: string[];
  voice: VoiceSettings;
  hud_theme: HudTheme;
  provider_urls: Record<string, string>;
  mcp_server_port: number;
  mcp_server_enabled: boolean;
}

export interface UiElement {
  id: string;
  role: string;
  name: string;
  bounds: [number, number, number, number];
  enabled: boolean;
  focused: boolean;
  is_password: boolean;
  supports_invoke: boolean;
  supports_value: boolean;
}

export interface ScreenDigest {
  timestamp_ms: number;
  monitor_id: number;
  width_px: number;
  height_px: number;
  scale_factor: number;
  focused_window: string;
  focused_app: string;
  focused_pid: number;
  dirty_ratio: number;
  settled: boolean;
  elements: UiElement[];
  redacted_windows: string[];
  delta_summary: string;
}

export interface OverlayShape {
  id: string;
  shape: string;
  x: number;
  y: number;
  w: number;
  h: number;
  color: string;
  label?: string;
  ttl_ms: number;
  created_at_ms: number;
}

export interface GhostCursorEvent {
  x: number;
  y: number;
  visible: boolean;
  clicking: boolean;
  color: string;
}

export interface PendingConfirmation {
  id: string;
  action_json: string;
  summary: string;
  tier: SafetyTier;
  reason: string;
  target_bounds?: [number, number, number, number];
  created_at: string;
}

export interface McpToolInfo {
  name: string;
  description: string;
  estimated_tokens: number;
}

export interface McpServerEntry {
  id: string;
  name: string;
  transport: string;
  command?: string;
  args: string[];
  url?: string;
  enabled: boolean;
  allowed_tools: string[];
  estimated_tokens: number;
  connected: boolean;
  tools: McpToolInfo[];
}

export interface SkillEntry {
  id: string;
  name: string;
  description: string;
  apps: string[];
  risk_tier: string;
  path: string;
  markdown: string;
  steps_jsonl: string;
}

export interface MemoryNote {
  id: string;
  scope: string;
  key: string;
  value: string;
  updated_at: string;
}

export interface TelemetrySnapshot {
  conductor_state: ConductorState;
  interaction_mode: InteractionMode;
  cursor_speed: CursorSpeed;
  preempted: boolean;
  last_override_ms: number | null;
  last_reflex_ms: number | null;
  last_first_action_ms: number | null;
  last_dirty_ratio: number;
  frames_captured: number;
  frames_emitted: number;
  sidecar_running: boolean;
  active_model: string;
  wake_word_listening: boolean;
}

export type ConductorEvent =
  | { type: 'state_changed'; state: ConductorState }
  | { type: 'stream_chunk'; thread_id: string; message_id: string; text: string }
  | { type: 'thinking_chunk'; thread_id: string; message_id: string; text: string }
  | { type: 'action_logged'; thread_id: string; entry: ActionTimelineEntry }
  | { type: 'overlay_add'; shape: OverlayShape }
  | { type: 'overlay_clear'; id?: string }
  | { type: 'hud_caption'; text: string }
  | { type: 'speak'; text: string }
  | { type: 'ghost_cursor'; cursor: GhostCursorEvent }
  | { type: 'confirm_required'; pending: PendingConfirmation }
  | { type: 'digest_updated'; digest: ScreenDigest }
  | { type: 'preempted'; reason: string; override_ms: number }
  | { type: 'run_finished'; thread_id: string; message: ChatMessage }
  | { type: 'run_error'; thread_id: string; error: string };

export const api = {
  getHardwareProfile: () => invoke<HardwareProfile>('get_hardware_profile'),
  getSettings: () => invoke<AppSettings>('get_settings'),
  saveSettings: (settings: AppSettings) => invoke<void>('save_settings', { settings }),
  setInteractionMode: (mode: InteractionMode) => invoke<AppSettings>('set_interaction_mode', { mode }),
  setCursorSpeed: (speed: CursorSpeed) => invoke<AppSettings>('set_cursor_speed', { speed }),
  setApiKey: (provider: string, key: string) => invoke<void>('set_api_key', { provider, key }),
  hasApiKey: (provider: string) => invoke<boolean>('has_api_key', { provider }),
  listRegistry: () => invoke<[ModelPreset[], ModelEntry[], boolean]>('list_registry'),
  discoverLocalModels: () => invoke<DiscoveredEndpoint[]>('discover_local_models'),
  downloadEngine: () => invoke<string>('download_engine'),
  downloadModel: (modelId: string) => invoke<string>('download_model', { modelId }),
  startLocalSidecar: (modelId: string) => invoke<string>('start_local_sidecar', { modelId }),
  stopLocalSidecar: () => invoke<void>('stop_local_sidecar'),

  listProjects: () => invoke<WorkspaceProject[]>('list_projects'),
  addProject: (rootPath: string) => invoke<WorkspaceProject>('add_project', { rootPath }),
  removeProject: (id: string) => invoke<void>('remove_project', { id }),
  listProjectFiles: (dirPath: string) => invoke<ProjectFileEntry[]>('list_project_files', { dirPath }),
  readProjectFile: (filePath: string) => invoke<string>('read_project_file', { filePath }),
  writeProjectFile: (filePath: string, content: string) =>
    invoke<void>('write_project_file', { filePath, content }),

  listThreads: (projectId: string) => invoke<ChatThread[]>('list_threads', { projectId }),
  createThread: (projectId: string, title: string, liveScreen: boolean) =>
    invoke<ChatThread>('create_thread', { projectId, title, liveScreen }),
  listMessages: (threadId: string) => invoke<ChatMessage[]>('list_messages', { threadId }),
  sendPrompt: (
    threadId: string,
    projectId: string,
    text: string,
    useLiveScreen: boolean,
    parentId?: string | null,
  ) =>
    invoke<ChatMessage>('send_prompt', {
      threadId,
      projectId,
      text,
      useLiveScreen,
      parentId: parentId ?? null,
    }),

  captureScreenNow: () => invoke<[ScreenDigest, string | null]>('capture_screen_now'),
  stopAgent: () => invoke<void>('stop_agent'),
  resolveConfirmation: (confirmId: string, approved: boolean) =>
    invoke<boolean>('resolve_confirmation', { confirmId, approved }),
  overlayDrawDemo: (label: string, x: number, y: number) =>
    invoke<void>('overlay_draw_demo', { label, x, y }),
  toggleHudWindow: () => invoke<boolean>('toggle_hud_window'),
  getTelemetry: () => invoke<TelemetrySnapshot>('get_telemetry'),

  listMcpServers: () => invoke<McpServerEntry[]>('list_mcp_servers'),
  importMcpJson: (rawJson: string) => invoke<McpServerEntry[]>('import_mcp_json', { rawJson }),
  connectMcpServer: (serverId: string) => invoke<McpServerEntry>('connect_mcp_server', { serverId }),
  deleteMcpServer: (serverId: string) => invoke<void>('delete_mcp_server', { serverId }),

  listSkills: () => invoke<SkillEntry[]>('list_skills'),
  saveRecordedSkill: (name: string, description: string) =>
    invoke<SkillEntry>('save_recorded_skill_cmd', { name, description }),
  listMemories: () => invoke<MemoryNote[]>('list_memories'),
  addMemory: (scope: string, key: string, value: string) =>
    invoke<MemoryNote>('add_memory', { scope, key, value }),
  listAudioDevices: () => invoke<string[]>('list_audio_devices'),

  onConductorEvent: (cb: (ev: ConductorEvent) => void): Promise<UnlistenFn> =>
    listen<ConductorEvent>('conductor-event', (e) => cb(e.payload)),
  onDownloadProgress: (cb: (p: DownloadProgress) => void): Promise<UnlistenFn> =>
    listen<DownloadProgress>('download-progress', (e) => cb(e.payload)),
  onHotkeySummon: (cb: () => void): Promise<UnlistenFn> =>
    listen('hotkey-summon', () => cb()),
};
