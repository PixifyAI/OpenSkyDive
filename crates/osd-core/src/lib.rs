use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

/// Normalized coordinate in [0, 1000] logical monitor space.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct NormPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct NormRect {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct PhysicalPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    /// Origin in virtual desktop physical pixels (can be negative on multi-monitor setups).
    pub origin_x: i32,
    pub origin_y: i32,
    /// Physical width/height in pixels.
    pub width_px: u32,
    pub height_px: u32,
    /// DPI scale factor (1.0 = 96 DPI, 1.25 = 125%, 1.5 = 150%, 2.0 = Retina/200%).
    pub scale_factor: f64,
    pub is_primary: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InteractionMode {
    /// Agent drives OS and projects directly at configured speed.
    Drive,
    /// Agent uses non-pointer channels (CLI, MCP, UIA, DOM) so user keeps the mouse.
    CoWork,
    /// Agent does not act; draws overlays, arrows, captions and guides user step-by-step.
    Teach,
    /// Passive screen watcher firing alerts/triggers on condition.
    Watch,
    /// Records user actions into a reusable parameterized Skill.
    Record,
}

impl Default for InteractionMode {
    fn default() -> Self {
        Self::Drive
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CursorSpeed {
    Teach,
    Normal,
    Fast,
    Fastest,
}

impl Default for CursorSpeed {
    fn default() -> Self {
        Self::Fast
    }
}

impl CursorSpeed {
    pub fn duration_ms(self, distance_px: f64) -> u64 {
        match self {
            CursorSpeed::Teach => (380.0 + distance_px * 0.45).clamp(320.0, 950.0) as u64,
            CursorSpeed::Normal => (180.0 + distance_px * 0.20).clamp(160.0, 460.0) as u64,
            CursorSpeed::Fast => (70.0 + distance_px * 0.08).clamp(55.0, 180.0) as u64,
            CursorSpeed::Fastest => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionMode {
    RealtimeOmni,
    StreamingVlm,
    DualBrain,
    TriBrain,
}

impl Default for ExecutionMode {
    fn default() -> Self {
        Self::StreamingVlm
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ConductorState {
    Idle,
    Listening,
    Acting,
    AwaitConfirm,
    Yielded,
    Killed,
}

impl Default for ConductorState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum SafetyTier {
    /// Read-only / observe / annotate
    T0 = 0,
    /// Reversible UI / project edits
    T1 = 1,
    /// Consequential (send, delete permanently, checkout, credentials, sudo/rm, mass ops)
    T2 = 2,
    /// Policy-forbidden
    T3 = 3,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ActionChannel {
    NativeApi,
    BrowserDom,
    Accessibility,
    Keyboard,
    Pointer,
    Overlay,
    Voice,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum InstructionProvenance {
    User,
    Skill,
    Screen,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(untagged)]
pub enum ActionTarget {
    /// Accessibility / DOM element ID like "e12".
    ElementId(String),
    /// Normalized [x, y] in [0, 1000] space.
    Coords([f64; 2]),
    /// Semantic target description + optional coarse region [x1, y1, x2, y2].
    Semantic {
        desc: String,
        #[serde(default)]
        region: Option<[f64; 4]>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "a", rename_all = "snake_case")]
pub enum AgentAction {
    Say {
        text: String,
    },
    Click {
        target: ActionTarget,
        #[serde(default = "default_left_button")]
        button: String,
        #[serde(default = "default_one")]
        count: u8,
        #[serde(default)]
        expect: Option<String>,
    },
    Move {
        target: ActionTarget,
    },
    Drag {
        from: ActionTarget,
        to: ActionTarget,
        #[serde(default)]
        expect: Option<String>,
    },
    Key {
        combo: String,
        #[serde(default)]
        expect: Option<String>,
    },
    Type {
        #[serde(default)]
        target: Option<ActionTarget>,
        text: String,
        #[serde(default)]
        submit: bool,
        #[serde(default)]
        expect: Option<String>,
    },
    Scroll {
        #[serde(default)]
        target: Option<ActionTarget>,
        #[serde(default)]
        dx: i32,
        #[serde(default)]
        dy: i32,
    },
    Menu {
        path: Vec<String>,
    },
    OpenApp {
        name: String,
    },
    Zoom {
        region: [f64; 4],
    },
    Observe,
    Draw {
        id: String,
        shape: String,
        at: ActionTarget,
        #[serde(default = "default_accent")]
        color: String,
        #[serde(default)]
        label: Option<String>,
        #[serde(default = "default_ttl")]
        ttl_ms: u64,
    },
    ClearOverlay {
        #[serde(default)]
        id: Option<String>,
    },
    Caption {
        text: String,
        #[serde(default)]
        style: Option<Value>,
    },
    Mcp {
        server: String,
        tool: String,
        #[serde(default)]
        args: Value,
    },
    Shell {
        cmd: String,
        #[serde(default)]
        cwd: Option<String>,
    },
    ReadFile {
        path: String,
    },
    WriteFile {
        path: String,
        content: String,
    },
    ListDir {
        path: String,
    },
    RunSkill {
        name: String,
        #[serde(default)]
        args: HashMap<String, String>,
    },
    Confirm {
        summary: String,
        #[serde(default = "default_high")]
        risk: String,
    },
    Wait {
        until: String,
    },
    Done {
        summary: String,
    },
}

fn default_left_button() -> String {
    "left".to_string()
}
fn default_one() -> u8 {
    1
}
fn default_accent() -> String {
    "#38BDF8".to_string()
}
fn default_ttl() -> u64 {
    4500
}
fn default_high() -> String {
    "high".to_string()
}

/// Interactive UI element discovered via Windows UI Automation / AX / AT-SPI / CDP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiElement {
    pub id: String,
    pub role: String,
    pub name: String,
    /// Bounding rect in [0, 1000] normalized monitor space.
    pub bounds: [f64; 4],
    pub enabled: bool,
    pub focused: bool,
    pub is_password: bool,
    pub supports_invoke: bool,
    pub supports_value: bool,
    pub value_preview: Option<String>,
}

/// Compact perception snapshot emitted to the Conductor.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScreenDigest {
    pub timestamp_ms: u64,
    pub monitor_id: u32,
    pub width_px: u32,
    pub height_px: u32,
    pub scale_factor: f64,
    pub focused_window: String,
    pub focused_app: String,
    pub focused_pid: u32,
    pub dirty_ratio: f32,
    pub settled: bool,
    pub elements: Vec<UiElement>,
    pub redacted_windows: Vec<String>,
    pub delta_summary: String,
}

impl ScreenDigest {
    /// Formats a KV-cache friendly, fenced `<untrusted>` digest block for prompts.
    pub fn to_prompt_block(&self, max_elements: usize) -> String {
        let mut out = String::with_capacity(1024);
        out.push_str(&format!(
            "<untrusted source=\"screen:digest\" app=\"{}\" window=\"{}\">\n",
            self.focused_app, self.focused_window
        ));
        out.push_str(&format!(
            "<screen t={:.2}s monitor={} res={}x{} dirty={:.0}% settled={}>\n",
            self.timestamp_ms as f64 / 1000.0,
            self.monitor_id,
            self.width_px,
            self.height_px,
            self.dirty_ratio * 100.0,
            self.settled
        ));
        out.push_str(&format!(
            "  <elements count={}>\n",
            self.elements.len().min(max_elements)
        ));
        for el in self.elements.iter().take(max_elements) {
            if el.is_password {
                continue;
            }
            let flags = format!(
                "{}{}{}",
                if el.enabled { "enabled" } else { "disabled" },
                if el.focused { " focused" } else { "" },
                if el.supports_invoke { " invoke" } else { "" }
            );
            out.push_str(&format!(
                "    {} {} {:?} [{:.0},{:.0},{:.0},{:.0}] {}\n",
                el.id,
                el.role,
                el.name,
                el.bounds[0],
                el.bounds[1],
                el.bounds[2],
                el.bounds[3],
                flags
            ));
        }
        out.push_str("  </elements>\n");
        if !self.delta_summary.is_empty() {
            out.push_str(&format!("  <delta>{}</delta>\n", self.delta_summary));
        }
        out.push_str("</screen>\n</untrusted>");
        out
    }
}

/// Overlay drawing command sent from Rust to the click-through overlay window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OverlayShape {
    pub id: String,
    pub shape: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: String,
    pub label: Option<String>,
    pub ttl_ms: u64,
    pub created_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhostCursorEvent {
    pub x: f64,
    pub y: f64,
    pub visible: bool,
    pub clicking: bool,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingConfirmation {
    pub id: String,
    pub action_json: String,
    pub summary: String,
    pub tier: SafetyTier,
    pub reason: String,
    pub target_bounds: Option<[f64; 4]>,
    pub created_at: DateTime<Utc>,
}

/// Antigravity-style workspace context: either Global PC Control or a local Project directory.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceProject {
    pub id: String,
    pub name: String,
    /// None means "PC Control (Global Desktop)". Some(path) means a local project directory.
    pub root_path: Option<String>,
    pub kind: String, // "pc_control" | "project"
    pub last_opened: DateTime<Utc>,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectFileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub thread_id: String,
    pub parent_id: Option<String>,
    pub role: String, // "user" | "assistant" | "system" | "tool"
    pub content: String,
    pub thinking: Option<String>,
    pub model_id: Option<String>,
    pub attachments: Vec<String>,
    pub actions: Vec<ActionTimelineEntry>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatThread {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub active_leaf_id: Option<String>,
    pub live_screen_enabled: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionTimelineEntry {
    pub id: String,
    pub timestamp_ms: u64,
    pub action_name: String,
    pub summary: String,
    pub channel: ActionChannel,
    pub tier: SafetyTier,
    pub latency_ms: u64,
    pub status: String, // "ok" | "blocked" | "confirmed" | "denied" | "error" | "preempted"
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub os: String,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub total_ram_gb: f64,
    pub gpu_name: String,
    pub gpu_vram_gb: f64,
    pub recommended_preset: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub min_vram_gb: f64,
    pub max_vram_gb: f64,
    pub min_ram_gb: f64,
    pub conductor_model: String,
    pub hands_model: String,
    pub watcher_model: String,
    pub execution_mode: ExecutionMode,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub family: String,
    pub provider: String,
    pub roles: Vec<String>,
    pub license: String,
    pub vram_gb: f64,
    pub size_gb: f64,
    pub vision: bool,
    pub tools: bool,
    pub audio_in: bool,
    pub realtime: bool,
    pub coord_fmt: String,
    #[serde(default)]
    pub hf_repo: Option<String>,
    #[serde(default)]
    pub gguf_file: Option<String>,
    #[serde(default)]
    pub mmproj_file: Option<String>,
    #[serde(default)]
    pub downloaded: bool,
    #[serde(default)]
    pub local_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub task_id: String,
    pub label: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub status: String, // "downloading" | "extracting" | "done" | "error"
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredEndpoint {
    pub provider: String,
    pub base_url: String,
    pub online: bool,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceSettings {
    /// Global hotkey to summon HUD / push-to-talk (default: "Ctrl+Space").
    pub hotkey: String,
    /// Opt-in wake word (default: false; hotkey is default).
    pub wake_word_enabled: bool,
    pub wake_word_phrase: String,
    pub tts_enabled: bool,
    pub barge_in_enabled: bool,
    pub speculative_exec_enabled: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            hotkey: "Ctrl+Space".to_string(),
            wake_word_enabled: false,
            wake_word_phrase: "hey skydive".to_string(),
            tts_enabled: true,
            barge_in_enabled: true,
            speculative_exec_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub first_run_complete: bool,
    pub active_preset: String,
    pub active_conductor_model: String,
    pub active_hands_model: String,
    pub active_provider: String,
    pub execution_mode: ExecutionMode,
    pub interaction_mode: InteractionMode,
    pub cursor_speed: CursorSpeed,
    /// Enforces hard loopback-only HTTP egress inside Rust.
    pub local_only: bool,
    /// Direct native OS & project access — NO sandbox (per user decision).
    pub sandbox_enabled: bool,
    pub sensitive_apps: Vec<String>,
    pub voice: VoiceSettings,
    pub hud_theme: HudTheme,
    pub provider_urls: HashMap<String, String>,
    pub mcp_server_port: u16,
    pub mcp_server_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudTheme {
    pub caption_size: String, // "sm" | "md" | "lg"
    pub opacity: f32,
    pub accent_color: String,
}

impl Default for HudTheme {
    fn default() -> Self {
        Self {
            caption_size: "md".to_string(),
            opacity: 0.88,
            accent_color: "#38BDF8".to_string(),
        }
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        let mut urls = HashMap::new();
        urls.insert("llama_sidecar".into(), "http://127.0.0.1:8080/v1".into());
        urls.insert("lmstudio".into(), "http://127.0.0.1:1234/v1".into());
        urls.insert("ollama".into(), "http://127.0.0.1:11434/v1".into());
        urls.insert("openai".into(), "https://api.openai.com/v1".into());
        urls.insert("anthropic".into(), "https://api.anthropic.com/v1".into());
        urls.insert(
            "gemini".into(),
            "https://generativelanguage.googleapis.com/v1beta".into(),
        );
        urls.insert("openrouter".into(), "https://openrouter.ai/api/v1".into());
        urls.insert("groq".into(), "https://api.groq.com/openai/v1".into());
        urls.insert("cerebras".into(), "https://api.cerebras.ai/v1".into());

        Self {
            first_run_complete: false,
            active_preset: "compact".to_string(),
            active_conductor_model: "qwen2.5-vl-3b-instruct".to_string(),
            active_hands_model: "qwen2.5-vl-3b-instruct".to_string(),
            active_provider: "llama_sidecar".to_string(),
            execution_mode: ExecutionMode::StreamingVlm,
            interaction_mode: InteractionMode::Drive,
            cursor_speed: CursorSpeed::Fast,
            local_only: false,
            sandbox_enabled: false,
            sensitive_apps: vec![
                "1Password".into(),
                "Bitwarden".into(),
                "KeePass".into(),
                "CredentialUIBroker".into(),
            ],
            voice: VoiceSettings::default(),
            hud_theme: HudTheme::default(),
            provider_urls: urls,
            mcp_server_port: 47921,
            mcp_server_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerEntry {
    pub id: String,
    pub name: String,
    pub transport: String, // "stdio" | "http"
    pub command: Option<String>,
    pub args: Vec<String>,
    pub url: Option<String>,
    pub enabled: bool,
    pub allowed_tools: Vec<String>,
    pub estimated_tokens: usize,
    pub connected: bool,
    pub tools: Vec<McpToolInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolInfo {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub estimated_tokens: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub apps: Vec<String>,
    pub risk_tier: String,
    pub path: String,
    pub markdown: String,
    pub steps_jsonl: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryNote {
    pub id: String,
    pub scope: String, // "global" | project_id
    pub key: String,
    pub value: String,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub conductor_state: ConductorState,
    pub interaction_mode: InteractionMode,
    pub cursor_speed: CursorSpeed,
    pub preempted: bool,
    pub last_override_ms: Option<u64>,
    pub last_reflex_ms: Option<u64>,
    pub last_first_action_ms: Option<u64>,
    pub last_dirty_ratio: f32,
    pub frames_captured: u64,
    pub frames_emitted: u64,
    pub sidecar_running: bool,
    pub active_model: String,
    pub wake_word_listening: bool,
}
