---
name: project.dev_check
description: Inspect the active project workspace, check dependencies and git/build health, and report actionable fixes.
apps: ["OpenSkyDive", "Terminal"]
risk_tier: T0
params:
  - name: command
    default: "npm run build"
---

# Project Health Check Skill

1. Inspect the active project root files.
2. Run `{{command}}` directly in the active project directory (no sandbox).
3. Highlight any warnings or errors with clickable file references.
