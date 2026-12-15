# OpenSkyDive

> **Real-time, voice-first computer use & multimodal project studio — fully local or frontier API, open source, built with Tauri v2 + Rust + React 19.**

OpenSkyDive brings **Skydive-class real-time desktop control** to Windows, macOS, and Linux without vendor lock-in, monthly cloud-quota burn, or bundled multi-gigabyte weights. Switch seamlessly between **PC Control (Global Desktop)** and **Local Project Workspaces** (with live file tree, inline editor, shell/MCP tools, and project-scoped sessions).

---

## Key Features

- **Real-Time Perception & Action Channel Ladder**
  - Native desktop capture into a **RAM-only ring buffer** (zero raw audio/video disk writes) with 16×16 perceptual tile delta gating, settle detection, and sensitive-window blackout redaction.
  - **Action Channel Ladder:** Prefers deterministic channels first (`File/Shell/MCP` → `Windows UI Automation` → `Keyboard` → `Grounded Pointer`) before moving the physical cursor.
  - **Streaming JSONL Action Execution:** Actions execute the moment each JSON object closes during token streaming.
  - **Reflex Layer (`< 80 ms`):** Instant no-model fast paths for common desktop commands (`scroll down`, `undo`, `open notepad`, `switch window`, etc.).
- **Five Live Interaction Modes**
  - **Drive** — Direct PC and project automation at tunable cursor speed (`Teach`, `Normal`, `Fast`, `Fastest`).
  - **Co-Work** — Acts via UI Automation, keyboard, shell, and MCP *without moving your physical mouse*.
  - **Teach** — Draws click-through circles, arrows, and live captions on your screen without clicking.
  - **Watch** — Passive screen monitoring.
  - **Record** — Captures workflows into reusable, parameterized `SKILL.md` + `steps.jsonl` Skills.
- **Human Always Wins (`< 10 ms` Hardware Preemption)**
  - Dedicated low-level OS input hook thread filters injected events (`LLMHF_INJECTED` / `LLKHF_INJECTED`) so moving your physical mouse (`> 4 px`), pressing a key, or double-tapping **`Esc`** preempts the agent immediately.
  - **Tier 0 / 1 / 2 / 3 Safety Gate:** Pauses for explicit confirmation before consequential actions (sending messages, permanent deletion, destructive shell commands), fences untrusted screen content, and enforces **Local-Only Mode** at the Rust HTTP client layer.
- **First-Run Hardware Probe & On-Demand Model Downloads**
  - Models are **never bundled in the repo or installer**. On first launch, OpenSkyDive probes your GPU VRAM, RAM, and CPU, recommends a matching preset (`Compact` 4 GB VRAM through `Heavy` 32 GB+ VRAM or `Cloud Omni`), and downloads `llama-server` (Vulkan) + GGUF weights on demand.
  - Works with **embedded llama.cpp**, **LM Studio**, **Ollama**, **vLLM**, **Google Gemini (3.8 Live / 2.5 Flash)**, **OpenAI**, **Anthropic Claude**, **OpenRouter**, and **Groq**. API keys are encrypted in your OS Keychain.
- **Voice-First UX**
  - Global hotkey default (**`Ctrl+Space`**) summons the floating transparent **Skydive HUD Pill** anywhere on your desktop.
  - Opt-in **Wake Word (`"Hey Skydive"`)** toggleable anytime in the HUD or Settings.
- **Native MCP Host & Skills**
  - Import standard `mcp.json` (`stdio` and Streamable HTTP) with live schema token-overhead metering.
  - Transparent full-screen click-through overlay excluded from screen capture (`WDA_EXCLUDEFROMCAPTURE`).

---

## Repository Layout

```text
OpenSkyDive/
├── OpenSkyDive.Agent.md     # Full architectural specification
├── Cargo.toml               # Rust workspace (13 core crates + Tauri app)
├── models/registry.toml     # Seed local GGUF & cloud model registry
├── skills/                  # Bundled starter Skills (SKILL.md + steps.jsonl)
├── crates/
│   ├── osd-core/            # Shared domain types & unified AgentAction schema
│   ├── osd-coords/          # DPI / multi-monitor / vendor coordinate transforms
│   ├── osd-capture/         # Native screen capture, delta gating & sensitive redaction
│   ├── osd-a11y/            # Windows UI Automation (InvokePattern / ValuePattern)
│   ├── osd-input/           # Bezier cursor, SendInput & <10ms hardware override hooks
│   ├── osd-safety/          # Tier 0–3 gate, prompt-injection fencing, egress lock
│   ├── osd-inference/       # Universal router, streaming JSONL parser & cloud/local adapters
│   ├── osd-sidecar/         # Hardware probe, first-run GGUF/llama-server downloader
│   ├── osd-audio/           # cpal RAM-only VAD & barge-in monitor
│   ├── osd-mcp/             # Native MCP client (stdio + HTTP) & server manifest
│   ├── osd-skills/          # Teach & Replay skills loader/recorder
│   ├── osd-store/           # SQLite workspaces/chats/memory + OS Keychain secrets
│   └── osd-orchestrator/    # Conductor state machine, Reflex layer & Action Ladder
├── src/                     # React 19 + TypeScript + Tailwind v4 UI (Workspace, HUD, Overlay)
└── src-tauri/               # Tauri v2 desktop shell & multi-window setup
```

---

## Quick Start (Build from Source)

### Prerequisites
- **Node.js** 20+ (`npm`)
- **Rust** stable toolchain (`rustup`)
- **Windows:** Visual Studio 2022 Build Tools (`Desktop development with C++`) + WebView2 (preinstalled on Windows 10/11)
- **macOS / Linux:** Standard [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/)

### Install & Run (Development)
```bash
npm install
npm run tauri dev
```

### Build Standalone Desktop Executable (Windows)
```bash
npm install
npm run build
cargo build --release -p openskydive --features custom-protocol
```
Run `target/release/openskydive.exe` (or double-click `launch.cmd` on Windows).

### Run Unit Tests
```bash
cargo test --workspace --exclude openskydive
```

---

## Privacy & Security

- **Zero raw media persistence:** Desktop frames and microphone buffers stay strictly in RAM.
- **No silent cloud fallback:** Enable **Local Only** in the top bar to block all non-loopback network requests inside Rust.
- **Direct native control (no sandbox):** OpenSkyDive directly operates your desktop and selected project folders, safeguarded by the Tier 0–3 Safety Gate, sensitive-window masking, and instant physical mouse / Double-`Esc` takeover.

---

## License

Apache License 2.0 — see [LICENSE](LICENSE).
