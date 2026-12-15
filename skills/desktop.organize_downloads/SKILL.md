---
name: desktop.organize_downloads
description: Scan the Downloads folder, categorize files into Docs/Images/Archives/Installers, and summarize changes.
apps: ["Explorer", "PowerShell"]
risk_tier: T1
params:
  - name: folder
    default: "~/Downloads"
---

# Organize Downloads Skill

1. Inspect files in `{{folder}}` via shell/filesystem tool (never permanently delete files).
2. Group extensions into subfolders (`Documents`, `Images`, `Archives`, `Installers`).
3. Present a summary card of moved items and log moves to the Undo Journal.
