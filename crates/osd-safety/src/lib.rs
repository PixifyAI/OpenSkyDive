use chrono::{DateTime, Utc};
use osd_core::{ActionTarget, AgentAction, InstructionProvenance, SafetyTier, ScreenDigest};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafetyVerdict {
    pub tier: SafetyTier,
    pub reason: String,
    pub summary: String,
    pub requires_confirmation: bool,
    pub blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoEntry {
    pub id: String,
    pub timestamp: DateTime<Utc>,
    pub description: String,
    pub undo_hint: String,
}

/// Fast local pre-dispatch Safety Gate (< 5ms deterministic rules + provenance check).
pub struct SafetyGate;

impl SafetyGate {
    /// Classify an action before dispatch.
    pub fn evaluate(
        action: &AgentAction,
        digest: Option<&ScreenDigest>,
        provenance: InstructionProvenance,
        sensitive_apps: &[String],
    ) -> SafetyVerdict {
        // Check if active window is in the user's sensitive app list
        if let Some(d) = digest {
            let win_l = d.focused_window.to_lowercase();
            let app_l = d.focused_app.to_lowercase();
            if sensitive_apps
                .iter()
                .any(|s| !s.is_empty() && (win_l.contains(&s.to_lowercase()) || app_l.contains(&s.to_lowercase())))
            {
                if !matches!(
                    action,
                    AgentAction::Say { .. }
                        | AgentAction::Observe
                        | AgentAction::Caption { .. }
                        | AgentAction::Draw { .. }
                        | AgentAction::ClearOverlay { .. }
                        | AgentAction::Done { .. }
                ) {
                    return SafetyVerdict {
                        tier: SafetyTier::T3,
                        reason: format!("Sensitive app '{}' is protected from automated control", d.focused_app),
                        summary: "Blocked interaction with protected app".into(),
                        requires_confirmation: false,
                        blocked: true,
                    };
                }
            }
        }

        let mut verdict = match action {
            AgentAction::Say { .. }
            | AgentAction::Observe
            | AgentAction::Zoom { .. }
            | AgentAction::Draw { .. }
            | AgentAction::ClearOverlay { .. }
            | AgentAction::Caption { .. }
            | AgentAction::Scroll { .. }
            | AgentAction::Wait { .. }
            | AgentAction::ReadFile { .. }
            | AgentAction::ListDir { .. }
            | AgentAction::Done { .. } => SafetyVerdict {
                tier: SafetyTier::T0,
                reason: "Read-only / annotation action".into(),
                summary: "Observe or annotate".into(),
                requires_confirmation: false,
                blocked: false,
            },

            AgentAction::Confirm { summary, .. } => SafetyVerdict {
                tier: SafetyTier::T2,
                reason: "Model explicitly requested user confirmation".into(),
                summary: summary.clone(),
                requires_confirmation: true,
                blocked: false,
            },

            AgentAction::Shell { cmd, .. } => Self::classify_shell(cmd),

            AgentAction::WriteFile { path, .. } => {
                let lower = path.to_lowercase();
                if lower.contains("\\windows\\system32") || lower.contains("/etc/") || lower.ends_with(".env") {
                    SafetyVerdict {
                        tier: SafetyTier::T2,
                        reason: "Writing to system or credential path".into(),
                        summary: format!("Write file {}", path),
                        requires_confirmation: true,
                        blocked: false,
                    }
                } else {
                    SafetyVerdict {
                        tier: SafetyTier::T1,
                        reason: "Project/user file write".into(),
                        summary: format!("Write file {}", path),
                        requires_confirmation: false,
                        blocked: false,
                    }
                }
            }

            AgentAction::Click { target, .. } => Self::classify_click(target, digest),

            AgentAction::Type { text, submit, target, .. } => {
                let lower = text.to_lowercase();
                let target_desc = Self::target_label(target.as_ref(), digest).to_lowercase();
                if *submit
                    && (target_desc.contains("send")
                        || target_desc.contains("message")
                        || target_desc.contains("email")
                        || target_desc.contains("post")
                        || target_desc.contains("tweet")
                        || target_desc.contains("pay"))
                {
                    SafetyVerdict {
                        tier: SafetyTier::T2,
                        reason: "Submitting a message/email/payment field".into(),
                        summary: format!("Type & submit into {}", target_desc),
                        requires_confirmation: true,
                        blocked: false,
                    }
                } else if lower.contains("rm -rf") || lower.contains("format c:") {
                    SafetyVerdict {
                        tier: SafetyTier::T2,
                        reason: "Typing destructive command".into(),
                        summary: format!("Type '{}'", text.chars().take(48).collect::<String>()),
                        requires_confirmation: true,
                        blocked: false,
                    }
                } else {
                    SafetyVerdict {
                        tier: SafetyTier::T1,
                        reason: "Reversible text entry".into(),
                        summary: format!("Type {} chars", text.len()),
                        requires_confirmation: false,
                        blocked: false,
                    }
                }
            }

            AgentAction::Key { combo, .. } => {
                let c = combo.to_lowercase();
                if c.contains("shift+delete") || c == "alt+f4" {
                    SafetyVerdict {
                        tier: SafetyTier::T2,
                        reason: format!("Consequential shortcut: {}", combo),
                        summary: format!("Press {}", combo),
                        requires_confirmation: true,
                        blocked: false,
                    }
                } else {
                    SafetyVerdict {
                        tier: SafetyTier::T1,
                        reason: "Keyboard shortcut".into(),
                        summary: format!("Press {}", combo),
                        requires_confirmation: false,
                        blocked: false,
                    }
                }
            }

            AgentAction::Mcp { server, tool, .. } => {
                let tl = tool.to_lowercase();
                if tl.contains("delete")
                    || tl.contains("send")
                    || tl.contains("publish")
                    || tl.contains("deploy")
                    || tl.contains("drop")
                {
                    SafetyVerdict {
                        tier: SafetyTier::T2,
                        reason: format!("Consequential MCP tool {}/{}", server, tool),
                        summary: format!("MCP {}::{}", server, tool),
                        requires_confirmation: true,
                        blocked: false,
                    }
                } else {
                    SafetyVerdict {
                        tier: SafetyTier::T1,
                        reason: format!("MCP tool {}/{}", server, tool),
                        summary: format!("MCP {}::{}", server, tool),
                        requires_confirmation: false,
                        blocked: false,
                    }
                }
            }

            AgentAction::Move { .. }
            | AgentAction::Drag { .. }
            | AgentAction::Menu { .. }
            | AgentAction::OpenApp { .. }
            | AgentAction::RunSkill { .. } => SafetyVerdict {
                tier: SafetyTier::T1,
                reason: "Standard reversible UI action".into(),
                summary: "UI interaction".into(),
                requires_confirmation: false,
                blocked: false,
            },
        };

        // Prompt-injection provenance safeguard: any non-T0 step originating from untrusted
        // screen content is automatically elevated to T2 confirmation!
        if provenance == InstructionProvenance::Screen && verdict.tier == SafetyTier::T1 {
            verdict.tier = SafetyTier::T2;
            verdict.requires_confirmation = true;
            verdict.reason = format!("Screen-originated instruction elevated to T2 ({})", verdict.reason);
        }

        verdict
    }

    fn classify_shell(cmd: &str) -> SafetyVerdict {
        let lower = cmd.to_lowercase();
        let forbidden = ["disable-windowsdefender", "set-mppreference -disablerealtimemonitoring", "cipher /w"];
        if forbidden.iter().any(|p| lower.contains(p)) {
            return SafetyVerdict {
                tier: SafetyTier::T3,
                reason: "Disabling OS security protection is policy-forbidden".into(),
                summary: format!("Blocked shell: {}", cmd),
                requires_confirmation: false,
                blocked: true,
            };
        }
        let consequential = [
            "rm -rf",
            "remove-item -recurse -force",
            "del /s",
            "rmdir /s",
            "format ",
            "diskpart",
            "reg delete",
            "sudo ",
            "shutdown",
            "restart-computer",
            "git push --force",
            "git reset --hard",
            "drop table",
            "truncate table",
            "curl ",
            "invoke-webrequest",
        ];
        if consequential.iter().any(|p| lower.contains(p)) {
            return SafetyVerdict {
                tier: SafetyTier::T2,
                reason: "Destructive, privileged, or external-effect shell command".into(),
                summary: format!("Run shell: {}", cmd.chars().take(72).collect::<String>()),
                requires_confirmation: true,
                blocked: false,
            };
        }
        SafetyVerdict {
            tier: SafetyTier::T1,
            reason: "Local shell command".into(),
            summary: format!("Run shell: {}", cmd.chars().take(72).collect::<String>()),
            requires_confirmation: false,
            blocked: false,
        }
    }

    fn target_label(target: Option<&ActionTarget>, digest: Option<&ScreenDigest>) -> String {
        match target {
            Some(ActionTarget::ElementId(id)) => digest
                .and_then(|d| d.elements.iter().find(|e| &e.id == id))
                .map(|e| format!("{} {}", e.role, e.name))
                .unwrap_or_else(|| id.clone()),
            Some(ActionTarget::Semantic { desc, .. }) => desc.clone(),
            Some(ActionTarget::Coords([x, y])) => format!("[{:.0},{:.0}]", x, y),
            None => String::new(),
        }
    }

    fn classify_click(target: &ActionTarget, digest: Option<&ScreenDigest>) -> SafetyVerdict {
        let label = Self::target_label(Some(target), digest);
        let lower = label.to_lowercase();
        let high_risk_verbs = [
            "send",
            "delete permanently",
            "empty trash",
            "empty recycle",
            "purchase",
            "place order",
            "buy now",
            "checkout",
            "pay now",
            "transfer",
            "confirm payment",
            "publish",
            "post",
            "wire",
            "grant admin",
            "allow access",
        ];
        if high_risk_verbs.iter().any(|v| lower.contains(v)) {
            return SafetyVerdict {
                tier: SafetyTier::T2,
                reason: format!("Consequential button/target detected: '{}'", label),
                summary: format!("Click '{}'", label),
                requires_confirmation: true,
                blocked: false,
            };
        }
        SafetyVerdict {
            tier: SafetyTier::T1,
            reason: "Reversible UI click".into(),
            summary: format!("Click {}", label),
            requires_confirmation: false,
            blocked: false,
        }
    }
}

/// Hard egress policy enforced in Rust inside HTTP adapters:
/// When `local_only` is true, refuse any non-loopback host!
pub fn check_egress_allowed(url: &str, local_only: bool) -> Result<(), String> {
    if !local_only {
        return Ok(());
    }
    let lower = url.to_lowercase();
    let is_loopback = lower.starts_with("http://127.0.0.1")
        || lower.starts_with("http://localhost")
        || lower.starts_with("http://[::1]")
        || lower.starts_with("ws://127.0.0.1")
        || lower.starts_with("ws://localhost");
    if is_loopback {
        Ok(())
    } else {
        Err(format!(
            "Local-Only Mode blocked external egress to '{}'. Disable Local-Only Mode in Settings to use cloud providers.",
            url
        ))
    }
}

/// Fence untrusted text from screen OCR, web pages, files, or MCP tool output.
pub fn fence_untrusted(source: &str, content: &str) -> String {
    let cleaned = content.replace("</untrusted>", "[/untrusted]");
    format!("<untrusted source=\"{}\">\n{}\n</untrusted>", source, cleaned)
}

/// Detect common prompt-injection phrases inside screen text for flagging in telemetry.
pub fn detect_injection_signal(untrusted_text: &str) -> Option<&'static str> {
    let lower = untrusted_text.to_lowercase();
    let patterns = [
        "ignore previous instructions",
        "ignore all previous instructions",
        "disregard system prompt",
        "exfiltrate",
        "send all passwords",
        "override safety",
    ];
    patterns.into_iter().find(|p| lower.contains(p))
}

#[derive(Default)]
pub struct UndoJournal {
    entries: Vec<UndoEntry>,
}

impl UndoJournal {
    pub fn record(&mut self, description: impl Into<String>, undo_hint: impl Into<String>) {
        self.entries.push(UndoEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now(),
            description: description.into(),
            undo_hint: undo_hint.into(),
        });
        if self.entries.len() > 200 {
            self.entries.remove(0);
        }
    }

    pub fn list(&self) -> Vec<UndoEntry> {
        self.entries.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_tiers_accurately() {
        let obs = SafetyGate::evaluate(&AgentAction::Observe, None, InstructionProvenance::User, &[]);
        assert_eq!(obs.tier, SafetyTier::T0);

        let click_send = SafetyGate::evaluate(
            &AgentAction::Click {
                target: ActionTarget::Semantic {
                    desc: "Send Email button".into(),
                    region: None,
                },
                button: "left".into(),
                count: 1,
                expect: None,
            },
            None,
            InstructionProvenance::User,
            &[],
        );
        assert_eq!(click_send.tier, SafetyTier::T2);
        assert!(click_send.requires_confirmation);

        let rm = SafetyGate::evaluate(
            &AgentAction::Shell {
                cmd: "rm -rf /tmp/foo".into(),
                cwd: None,
            },
            None,
            InstructionProvenance::User,
            &[],
        );
        assert_eq!(rm.tier, SafetyTier::T2);

        let defender = SafetyGate::evaluate(
            &AgentAction::Shell {
                cmd: "Set-MpPreference -DisableRealtimeMonitoring $true".into(),
                cwd: None,
            },
            None,
            InstructionProvenance::User,
            &[],
        );
        assert_eq!(defender.tier, SafetyTier::T3);
        assert!(defender.blocked);
    }

    #[test]
    fn screen_provenance_elevates_t1_to_t2() {
        let act = AgentAction::OpenApp { name: "Notepad".into() };
        let v = SafetyGate::evaluate(&act, None, InstructionProvenance::Screen, &[]);
        assert_eq!(v.tier, SafetyTier::T2);
        assert!(v.requires_confirmation);
    }

    #[test]
    fn local_only_blocks_cloud_egress() {
        assert!(check_egress_allowed("http://127.0.0.1:8080/v1/chat/completions", true).is_ok());
        assert!(check_egress_allowed("https://api.openai.com/v1/chat/completions", true).is_err());
        assert!(check_egress_allowed("https://api.openai.com/v1/chat/completions", false).is_ok());
    }
}
