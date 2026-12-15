use anyhow::Result;
use chrono::{DateTime, Utc};
use osd_core::{AppSettings, ChatMessage, ChatThread, McpServerEntry, MemoryNote, WorkspaceProject};
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

impl Store {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                root_path TEXT,
                kind TEXT NOT NULL,
                last_opened TEXT NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS threads (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                title TEXT NOT NULL,
                active_leaf_id TEXT,
                live_screen_enabled INTEGER NOT NULL DEFAULT 1,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                parent_id TEXT,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                thinking TEXT,
                model_id TEXT,
                attachments_json TEXT NOT NULL DEFAULT '[]',
                actions_json TEXT NOT NULL DEFAULT '[]',
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS kv (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS memories (
                id TEXT PRIMARY KEY,
                scope TEXT NOT NULL,
                key TEXT NOT NULL,
                value TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS mcp_servers (
                id TEXT PRIMARY KEY,
                json TEXT NOT NULL
            );
            ",
        )?;

        let store = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        store.ensure_default_pc_control_project()?;
        Ok(store)
    }

    fn ensure_default_pc_control_project(&self) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM projects WHERE id = 'pc-control'",
            [],
            |r| r.get(0),
        )?;
        if count == 0 {
            let now = Utc::now().to_rfc3339();
            conn.execute(
                "INSERT INTO projects (id, name, root_path, kind, last_opened, pinned) VALUES (?1, ?2, NULL, 'pc_control', ?3, 1)",
                params!["pc-control", "PC Control (Desktop)", now],
            )?;
        }
        Ok(())
    }

    pub fn list_projects(&self) -> Result<Vec<WorkspaceProject>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, name, root_path, kind, last_opened, pinned FROM projects ORDER BY pinned DESC, last_opened DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let dt_str: String = r.get(4)?;
            let last_opened = DateTime::parse_from_rfc3339(&dt_str)
                .map(|d| d.with_timezone(&Utc))
                .unwrap_or_else(|_| Utc::now());
            Ok(WorkspaceProject {
                id: r.get(0)?,
                name: r.get(1)?,
                root_path: r.get(2)?,
                kind: r.get(3)?,
                last_opened,
                pinned: r.get::<_, i64>(5)? != 0,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn add_project(&self, name: &str, root_path: &str) -> Result<WorkspaceProject> {
        let conn = self.conn.lock().unwrap();
        // Return existing project if same root_path already added
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM projects WHERE root_path = ?1",
                params![root_path],
                |r| r.get(0),
            )
            .ok();
        let now = Utc::now();
        if let Some(id) = existing {
            conn.execute(
                "UPDATE projects SET last_opened = ?1 WHERE id = ?2",
                params![now.to_rfc3339(), id],
            )?;
            drop(conn);
            return self
                .list_projects()?
                .into_iter()
                .find(|p| p.id == id)
                .ok_or_else(|| anyhow::anyhow!("Project vanished"));
        }

        let proj = WorkspaceProject {
            id: Uuid::new_v4().to_string(),
            name: name.to_string(),
            root_path: Some(root_path.to_string()),
            kind: "project".to_string(),
            last_opened: now,
            pinned: false,
        };
        conn.execute(
            "INSERT INTO projects (id, name, root_path, kind, last_opened, pinned) VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![proj.id, proj.name, proj.root_path, proj.kind, proj.last_opened.to_rfc3339()],
        )?;
        Ok(proj)
    }

    pub fn remove_project(&self, id: &str) -> Result<()> {
        if id == "pc-control" {
            return Ok(());
        }
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_threads(&self, project_id: &str) -> Result<Vec<ChatThread>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, title, active_leaf_id, live_screen_enabled, created_at, updated_at FROM threads WHERE project_id = ?1 ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map(params![project_id], |r| {
            let c: String = r.get(5)?;
            let u: String = r.get(6)?;
            Ok(ChatThread {
                id: r.get(0)?,
                project_id: r.get(1)?,
                title: r.get(2)?,
                active_leaf_id: r.get(3)?,
                live_screen_enabled: r.get::<_, i64>(4)? != 0,
                created_at: DateTime::parse_from_rfc3339(&c)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
                updated_at: DateTime::parse_from_rfc3339(&u)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn create_thread(&self, project_id: &str, title: &str, live_screen: bool) -> Result<ChatThread> {
        let now = Utc::now();
        let thread = ChatThread {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            title: title.to_string(),
            active_leaf_id: None,
            live_screen_enabled: live_screen,
            created_at: now,
            updated_at: now,
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO threads (id, project_id, title, active_leaf_id, live_screen_enabled, created_at, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                thread.id,
                thread.project_id,
                thread.title,
                thread.active_leaf_id,
                if thread.live_screen_enabled { 1 } else { 0 },
                thread.created_at.to_rfc3339(),
                thread.updated_at.to_rfc3339()
            ],
        )?;
        Ok(thread)
    }

    pub fn append_message(&self, msg: &ChatMessage) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO messages (id, thread_id, parent_id, role, content, thinking, model_id, attachments_json, actions_json, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![
                msg.id,
                msg.thread_id,
                msg.parent_id,
                msg.role,
                msg.content,
                msg.thinking,
                msg.model_id,
                serde_json::to_string(&msg.attachments)?,
                serde_json::to_string(&msg.actions)?,
                msg.created_at.to_rfc3339(),
            ],
        )?;
        conn.execute(
            "UPDATE threads SET active_leaf_id = ?1, updated_at = ?2 WHERE id = ?3",
            params![msg.id, Utc::now().to_rfc3339(), msg.thread_id],
        )?;
        Ok(())
    }

    pub fn list_messages(&self, thread_id: &str) -> Result<Vec<ChatMessage>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, thread_id, parent_id, role, content, thinking, model_id, attachments_json, actions_json, created_at FROM messages WHERE thread_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![thread_id], |r| {
            let att: String = r.get(7)?;
            let act: String = r.get(8)?;
            let dt: String = r.get(9)?;
            Ok(ChatMessage {
                id: r.get(0)?,
                thread_id: r.get(1)?,
                parent_id: r.get(2)?,
                role: r.get(3)?,
                content: r.get(4)?,
                thinking: r.get(5)?,
                model_id: r.get(6)?,
                attachments: serde_json::from_str(&att).unwrap_or_default(),
                actions: serde_json::from_str(&act).unwrap_or_default(),
                created_at: DateTime::parse_from_rfc3339(&dt)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn load_settings(&self) -> AppSettings {
        let conn = self.conn.lock().unwrap();
        let raw: Option<String> = conn
            .query_row("SELECT value FROM kv WHERE key = 'settings'", [], |r| r.get(0))
            .ok();
        raw.and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO kv (key, value) VALUES ('settings', ?1)",
            params![serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    pub fn list_mcp_servers(&self) -> Vec<McpServerEntry> {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare("SELECT json FROM mcp_servers") else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else {
            return Vec::new();
        };
        rows.flatten()
            .filter_map(|s| serde_json::from_str(&s).ok())
            .collect()
    }

    pub fn save_mcp_server(&self, srv: &McpServerEntry) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO mcp_servers (id, json) VALUES (?1, ?2)",
            params![srv.id, serde_json::to_string(srv)?],
        )?;
        Ok(())
    }

    pub fn delete_mcp_server(&self, id: &str) -> Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM mcp_servers WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_memories(&self) -> Vec<MemoryNote> {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) =
            conn.prepare("SELECT id, scope, key, value, updated_at FROM memories ORDER BY updated_at DESC")
        else {
            return Vec::new();
        };
        let Ok(rows) = stmt.query_map([], |r| {
            let dt: String = r.get(4)?;
            Ok(MemoryNote {
                id: r.get(0)?,
                scope: r.get(1)?,
                key: r.get(2)?,
                value: r.get(3)?,
                updated_at: DateTime::parse_from_rfc3339(&dt)
                    .map(|d| d.with_timezone(&Utc))
                    .unwrap_or_else(|_| Utc::now()),
            })
        }) else {
            return Vec::new();
        };
        rows.flatten().collect()
    }

    pub fn upsert_memory(&self, scope: &str, key: &str, value: &str) -> Result<MemoryNote> {
        let note = MemoryNote {
            id: Uuid::new_v4().to_string(),
            scope: scope.to_string(),
            key: key.to_string(),
            value: value.to_string(),
            updated_at: Utc::now(),
        };
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO memories (id, scope, key, value, updated_at) VALUES (?1,?2,?3,?4,?5)",
            params![note.id, note.scope, note.key, note.value, note.updated_at.to_rfc3339()],
        )?;
        Ok(note)
    }

    /// Store API key securely in the OS Keychain (Windows Credential Manager / macOS Keychain).
    pub fn set_api_key(&self, provider: &str, key: &str) -> Result<()> {
        let entry = keyring::Entry::new("OpenSkyDive", provider)?;
        if key.trim().is_empty() {
            let _ = entry.delete_credential();
        } else {
            entry.set_password(key.trim())?;
        }
        Ok(())
    }

    pub fn get_api_key(&self, provider: &str) -> Option<String> {
        let entry = keyring::Entry::new("OpenSkyDive", provider).ok()?;
        entry.get_password().ok().filter(|s| !s.is_empty())
    }
}
