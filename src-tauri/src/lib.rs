use osd_audio::AudioVadMonitor;
use osd_capture::exclude_hwnd_from_capture;
use osd_core::{
    AppSettings, ChatMessage, ChatThread, ConductorState, CursorSpeed, DiscoveredEndpoint,
    HardwareProfile, InteractionMode, McpServerEntry, MemoryNote, ModelEntry, ModelPreset,
    OverlayShape, ProjectFileEntry, ScreenDigest, SkillEntry, TelemetrySnapshot, WorkspaceProject,
};
use osd_inference::{discover_local_endpoints, load_registry, load_registry_str, RegistryFile};
use osd_input::{start_hardware_monitor, PreemptController, PreemptReason};
use osd_mcp::{estimate_tool_tokens, parse_mcp_json, probe_mcp_server};
use osd_orchestrator::{ConductorEvent, ConductorRuntime};
use osd_sidecar::{
    app_data_dir, download_model_weights, ensure_llama_server, llama_server_path, model_local_path,
    probe_hardware, SidecarManager,
};
use osd_skills::{load_skills_from_dir, save_recorded_skill};
use osd_store::Store;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub struct AppState {
    pub store: Store,
    pub conductor: Arc<ConductorRuntime>,
    pub sidecar: SidecarManager,
    pub audio: AudioVadMonitor,
    pub registry_path: PathBuf,
    pub skills_dir: PathBuf,
}

fn find_repo_file(rel: &str) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let direct = cwd.join(rel);
    if direct.exists() {
        return direct;
    }
    let parent = cwd.join("..").join(rel);
    if parent.exists() {
        return parent;
    }
    app_data_dir().join(rel)
}

const EMBEDDED_REGISTRY_TOML: &str = include_str!("../../models/registry.toml");

fn read_registry_with_fallback(path: &std::path::Path) -> Result<RegistryFile, String> {
    load_registry(path)
        .or_else(|_| load_registry_str(EMBEDDED_REGISTRY_TOML))
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_hardware_profile() -> HardwareProfile {
    tokio::task::spawn_blocking(probe_hardware)
        .await
        .unwrap_or_else(|_| HardwareProfile {
            os: std::env::consts::OS.to_string(),
            cpu_brand: "CPU".into(),
            cpu_cores: 4,
            total_ram_gb: 8.0,
            gpu_name: "System GPU".into(),
            gpu_vram_gb: 4.0,
            recommended_preset: "compact".into(),
        })
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.store.load_settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.store.save_settings(&settings).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_interaction_mode(state: State<'_, AppState>, mode: InteractionMode) -> Result<AppSettings, String> {
    let mut s = state.store.load_settings();
    s.interaction_mode = mode;
    state.store.save_settings(&s).map_err(|e| e.to_string())?;
    Ok(s)
}

#[tauri::command]
fn set_cursor_speed(state: State<'_, AppState>, speed: CursorSpeed) -> Result<AppSettings, String> {
    let mut s = state.store.load_settings();
    s.cursor_speed = speed;
    state.store.save_settings(&s).map_err(|e| e.to_string())?;
    Ok(s)
}

#[tauri::command]
fn set_api_key(state: State<'_, AppState>, provider: String, key: String) -> Result<(), String> {
    state
        .store
        .set_api_key(&provider, &key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn has_api_key(state: State<'_, AppState>, provider: String) -> bool {
    state.store.get_api_key(&provider).is_some()
}

#[tauri::command]
fn list_registry(state: State<'_, AppState>) -> Result<(Vec<ModelPreset>, Vec<ModelEntry>, bool), String> {
    let mut reg = read_registry_with_fallback(&state.registry_path)?;
    for m in &mut reg.model {
        if let Some(p) = model_local_path(m) {
            m.downloaded = true;
            m.local_path = Some(p.to_string_lossy().to_string());
        }
    }
    let engine_ready = llama_server_path().exists();
    Ok((reg.preset, reg.model, engine_ready))
}

#[tauri::command]
async fn discover_local_models() -> Vec<DiscoveredEndpoint> {
    discover_local_endpoints().await
}

#[tauri::command]
async fn download_engine(app: AppHandle) -> Result<String, String> {
    let app_clone = app.clone();
    let path = ensure_llama_server(move |prog| {
        let _ = app_clone.emit("download-progress", prog);
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
async fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    model_id: String,
) -> Result<String, String> {
    let reg = read_registry_with_fallback(&state.registry_path)?;
    let model = reg
        .model
        .into_iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| format!("Model '{}' not found in registry", model_id))?;

    let app_clone = app.clone();
    let path = download_model_weights(&model, move |prog| {
        let _ = app_clone.emit("download-progress", prog);
    })
    .await
    .map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
fn start_local_sidecar(state: State<'_, AppState>, model_id: String) -> Result<String, String> {
    let reg = read_registry_with_fallback(&state.registry_path)?;
    let model = reg
        .model
        .into_iter()
        .find(|m| m.id == model_id)
        .ok_or_else(|| format!("Model '{}' not found", model_id))?;
    state.sidecar.start(&model, 8080).map_err(|e| e.to_string())?;
    Ok(format!("Started llama-server on http://127.0.0.1:8080/v1 with {}", model.name))
}

#[tauri::command]
fn stop_local_sidecar(state: State<'_, AppState>) {
    state.sidecar.stop();
}

// --- Antigravity-Style Projects & File Explorer ---

#[tauri::command]
fn list_projects(state: State<'_, AppState>) -> Result<Vec<WorkspaceProject>, String> {
    state.store.list_projects().map_err(|e| e.to_string())
}

#[tauri::command]
fn add_project(state: State<'_, AppState>, root_path: String) -> Result<WorkspaceProject, String> {
    let p = PathBuf::from(&root_path);
    let name = p
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Project")
        .to_string();
    state
        .store
        .add_project(&name, &root_path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn remove_project(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.store.remove_project(&id).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_project_files(dir_path: String) -> Result<Vec<ProjectFileEntry>, String> {
    let rd = std::fs::read_dir(&dir_path).map_err(|e| e.to_string())?;
    let mut entries: Vec<ProjectFileEntry> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if name == "node_modules" || name == "target" || name == ".git" {
                return None;
            }
            let meta = e.metadata().ok()?;
            Some(ProjectFileEntry {
                name,
                path: e.path().to_string_lossy().to_string(),
                is_dir: meta.is_dir(),
                size_bytes: meta.len(),
            })
        })
        .collect();
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(entries)
}

#[tauri::command]
fn read_project_file(file_path: String) -> Result<String, String> {
    let bytes = std::fs::read(&file_path).map_err(|e| e.to_string())?;
    let slice = &bytes[..bytes.len().min(200_000)];
    Ok(String::from_utf8_lossy(slice).to_string())
}

#[tauri::command]
fn write_project_file(file_path: String, content: String) -> Result<(), String> {
    std::fs::write(&file_path, content).map_err(|e| e.to_string())
}

// --- Chat Threads & Messages ---

#[tauri::command]
fn list_threads(state: State<'_, AppState>, project_id: String) -> Result<Vec<ChatThread>, String> {
    state
        .store
        .list_threads(&project_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_thread(
    state: State<'_, AppState>,
    project_id: String,
    title: String,
    live_screen: bool,
) -> Result<ChatThread, String> {
    state
        .store
        .create_thread(&project_id, &title, live_screen)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_messages(state: State<'_, AppState>, thread_id: String) -> Result<Vec<ChatMessage>, String> {
    state
        .store
        .list_messages(&thread_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_prompt(
    state: State<'_, AppState>,
    thread_id: String,
    project_id: String,
    text: String,
    use_live_screen: bool,
    parent_id: Option<String>,
) -> Result<ChatMessage, String> {
    let project = state
        .store
        .list_projects()
        .ok()
        .and_then(|ps| ps.into_iter().find(|p| p.id == project_id));
    state
        .conductor
        .run_user_prompt(thread_id, project, text, use_live_screen, parent_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn capture_screen_now(state: State<'_, AppState>) -> Result<(ScreenDigest, Option<String>), String> {
    state
        .conductor
        .capture_perception(true)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn stop_agent(state: State<'_, AppState>) {
    state
        .conductor
        .preempt
        .trigger_preempt(PreemptReason::DoubleEscapeKill);
    state.conductor.set_state(ConductorState::Idle);
}

#[tauri::command]
fn resolve_confirmation(state: State<'_, AppState>, confirm_id: String, approved: bool) -> bool {
    state.conductor.resolve_confirmation(&confirm_id, approved)
}

#[tauri::command]
fn overlay_draw_demo(app: AppHandle, label: String, x: f64, y: f64) {
    if let Some(ov) = app.get_webview_window("overlay") {
        let _ = ov.set_ignore_cursor_events(true);
        let _ = ov.show();
    }
    let shape = OverlayShape {
        id: uuid::Uuid::new_v4().to_string(),
        shape: "circle".into(),
        x,
        y,
        w: 64.0,
        h: 64.0,
        color: "#38BDF8".into(),
        label: Some(label),
        ttl_ms: 4500,
        created_at_ms: osd_capture::now_ms(),
    };
    let _ = app.emit(
        "conductor-event",
        ConductorEvent::OverlayAdd { shape },
    );
}

#[tauri::command]
fn toggle_hud_window(app: AppHandle) -> Result<bool, String> {
    if let Some(hud) = app.get_webview_window("hud") {
        let vis = hud.is_visible().unwrap_or(false);
        if vis {
            let _ = hud.hide();
            Ok(false)
        } else {
            let _ = hud.show();
            let _ = hud.set_focus();
            Ok(true)
        }
    } else {
        Ok(false)
    }
}

#[tauri::command]
fn get_telemetry(state: State<'_, AppState>) -> TelemetrySnapshot {
    let settings = state.store.load_settings();
    let ring = state.conductor.ring.lock().unwrap();
    let last_dirty = state
        .conductor
        .latest_digest
        .lock()
        .unwrap()
        .as_ref()
        .map(|d| d.dirty_ratio)
        .unwrap_or(0.0);
    TelemetrySnapshot {
        conductor_state: state.conductor.current_state(),
        interaction_mode: settings.interaction_mode,
        cursor_speed: settings.cursor_speed,
        preempted: state.conductor.preempt.is_preempted(),
        last_override_ms: state.conductor.preempt.last_override_ms(),
        last_reflex_ms: *state.conductor.last_reflex_ms.lock().unwrap(),
        last_first_action_ms: *state.conductor.last_first_action_ms.lock().unwrap(),
        last_dirty_ratio: last_dirty,
        frames_captured: ring.total_captured,
        frames_emitted: ring.total_emitted,
        sidecar_running: state.sidecar.is_running(),
        active_model: settings.active_conductor_model,
        wake_word_listening: settings.voice.wake_word_enabled,
    }
}

// --- MCP Client & Server ---

#[tauri::command]
fn list_mcp_servers(state: State<'_, AppState>) -> Vec<McpServerEntry> {
    state.store.list_mcp_servers()
}

#[tauri::command]
fn import_mcp_json(state: State<'_, AppState>, raw_json: String) -> Result<Vec<McpServerEntry>, String> {
    let entries = parse_mcp_json(&raw_json).map_err(|e| e.to_string())?;
    for e in &entries {
        state.store.save_mcp_server(e).map_err(|err| err.to_string())?;
    }
    Ok(state.store.list_mcp_servers())
}

#[tauri::command]
async fn connect_mcp_server(state: State<'_, AppState>, server_id: String) -> Result<McpServerEntry, String> {
    let mut srv = state
        .store
        .list_mcp_servers()
        .into_iter()
        .find(|s| s.id == server_id)
        .ok_or_else(|| "MCP server not found".to_string())?;
    let tools = probe_mcp_server(&srv).await.map_err(|e| e.to_string())?;
    srv.estimated_tokens = estimate_tool_tokens(&tools);
    srv.tools = tools;
    srv.connected = true;
    state.store.save_mcp_server(&srv).map_err(|e| e.to_string())?;
    Ok(srv)
}

#[tauri::command]
fn delete_mcp_server(state: State<'_, AppState>, server_id: String) -> Result<(), String> {
    state
        .store
        .delete_mcp_server(&server_id)
        .map_err(|e| e.to_string())
}

// --- Skills & Memory ---

#[tauri::command]
fn list_skills(state: State<'_, AppState>) -> Vec<SkillEntry> {
    load_skills_from_dir(&state.skills_dir)
}

#[tauri::command]
fn save_recorded_skill_cmd(
    state: State<'_, AppState>,
    name: String,
    description: String,
) -> Result<SkillEntry, String> {
    let acts = state.conductor.recorded_actions.lock().unwrap().clone();
    save_recorded_skill(&state.skills_dir, &name, &description, &acts).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_memories(state: State<'_, AppState>) -> Vec<MemoryNote> {
    state.store.list_memories()
}

#[tauri::command]
fn add_memory(state: State<'_, AppState>, scope: String, key: String, value: String) -> Result<MemoryNote, String> {
    state
        .store
        .upsert_memory(&scope, &key, &value)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_audio_devices() -> Vec<String> {
    AudioVadMonitor::list_input_devices()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .try_init()
        .ok();

    let db_path = app_data_dir().join("openskydive.db");
    let store = Store::open(&db_path).expect("failed to open OpenSkyDive SQLite database");
    let registry_path = find_repo_file("models/registry.toml");
    let skills_dir = find_repo_file("skills");

    // Late-bound AppHandle so AppState can be registered via Builder::manage() BEFORE any WebView2 window spawns!
    let app_handle_slot: Arc<OnceLock<AppHandle>> = Arc::new(OnceLock::new());
    let emit_slot = Arc::clone(&app_handle_slot);
    let emit_cb: Arc<dyn Fn(ConductorEvent) + Send + Sync> = Arc::new(move |ev| {
        if let Some(h) = emit_slot.get() {
            let needs_overlay = match &ev {
                ConductorEvent::OverlayAdd { .. } | ConductorEvent::HudCaption { .. } => true,
                ConductorEvent::GhostCursor { cursor } => cursor.visible,
                _ => false,
            };
            if needs_overlay {
                if let Some(ov) = h.get_webview_window("overlay") {
                    let _ = ov.set_ignore_cursor_events(true);
                    let _ = ov.show();
                }
            }
            let _ = h.emit("conductor-event", ev);
        }
    });

    let preempt = PreemptController::new();
    let conductor = Arc::new(ConductorRuntime::new(
        store.clone(),
        preempt.clone(),
        Arc::clone(&emit_cb),
    ));
    let state = AppState {
        store,
        conductor,
        sidecar: SidecarManager::default(),
        audio: AudioVadMonitor::new(),
        registry_path,
        skills_dir,
    };

    tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(move |app| {
            let handle = app.handle().clone();
            let _ = app_handle_slot.set(handle.clone());

            // Start real Windows LL mouse/keyboard physical-override hook (<10ms preemption + Double-Esc)
            let hook_emit = Arc::clone(&emit_cb);
            let hook_preempt = preempt.clone();
            start_hardware_monitor(
                preempt,
                Arc::new(move |reason| {
                    let msg = match reason {
                        PreemptReason::PhysicalMouse => "Physical mouse moved — you have control",
                        PreemptReason::PhysicalKeyboard => "Physical key pressed — you have control",
                        PreemptReason::DoubleEscapeKill => "Double-Esc kill switch — agent halted",
                    };
                    hook_emit(ConductorEvent::Preempted {
                        reason: msg.into(),
                        override_ms: hook_preempt.last_override_ms().unwrap_or(1),
                    });
                    hook_emit(ConductorEvent::HudCaption { text: msg.into() });
                }),
            );

            // Configure click-through transparent Overlay window + WDA_EXCLUDEFROMCAPTURE!
            if let Some(overlay) = app.get_webview_window("overlay") {
                let _ = overlay.set_ignore_cursor_events(true);
                #[cfg(windows)]
                if let Ok(hwnd) = overlay.hwnd() {
                    let _ = exclude_hwnd_from_capture(hwnd.0 as isize);
                }
            }

            // Exclude floating HUD pill from screen capture too
            if let Some(hud) = app.get_webview_window("hud") {
                #[cfg(windows)]
                if let Ok(hwnd) = hud.hwnd() {
                    let _ = exclude_hwnd_from_capture(hwnd.0 as isize);
                }
            }

            // Register default global hotkey (Ctrl+Space) to summon/focus the Skydive HUD & voice!
            let hk_handle = handle.clone();
            let _ = app.global_shortcut().on_shortcut("Control+Space", move |_app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    if let Some(hud) = hk_handle.get_webview_window("hud") {
                        let vis = hud.is_visible().unwrap_or(false);
                        if vis {
                            let _ = hud.hide();
                        } else {
                            let _ = hud.show();
                            let _ = hud.set_focus();
                            let _ = hk_handle.emit("hotkey-summon", true);
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_hardware_profile,
            get_settings,
            save_settings,
            set_interaction_mode,
            set_cursor_speed,
            set_api_key,
            has_api_key,
            list_registry,
            discover_local_models,
            download_engine,
            download_model,
            start_local_sidecar,
            stop_local_sidecar,
            list_projects,
            add_project,
            remove_project,
            list_project_files,
            read_project_file,
            write_project_file,
            list_threads,
            create_thread,
            list_messages,
            send_prompt,
            capture_screen_now,
            stop_agent,
            resolve_confirmation,
            overlay_draw_demo,
            toggle_hud_window,
            get_telemetry,
            list_mcp_servers,
            import_mcp_json,
            connect_mcp_server,
            delete_mcp_server,
            list_skills,
            save_recorded_skill_cmd,
            list_memories,
            add_memory,
            list_audio_devices,
        ])
        .run(tauri::generate_context!())
        .expect("error while running OpenSkyDive");
}
