# Contributing to OpenSkyDive

Thanks for contributing to OpenSkyDive! Please read [OpenSkyDive.Agent.md](OpenSkyDive.Agent.md) for the full architecture and engineering standards before opening a PR.

## Development Workflow

1. Install dependencies: `npm install`
2. Run Rust unit tests: `cargo test --workspace --exclude openskydive`
3. Verify frontend TypeScript & production bundle: `npm run build`
4. Run live app in dev mode: `npm run tauri dev`

## Core Standards

- Keep all OS-specific code behind traits (`ScreenCapturer`, `AccessibilityProvider`, `InputDriver`) with `#[cfg(target_os = ...)]` modules so Windows, macOS, and Linux compile cleanly.
- Never persist raw screen frames or microphone PCM audio to disk.
- Never block the Tokio async executor with capture, hooks, or image encoding—use dedicated threads or `spawn_blocking`.
- Include unit tests for coordinate math, action parsing, safety classification, or delta gating changes.
