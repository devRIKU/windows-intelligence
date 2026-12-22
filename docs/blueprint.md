# `windows-intelligence` — Unified Multi-Agent Blueprint (Post-Critique)

> **Status:** Revised Unified Spec — ready for sign-off before Phase 0 coding.  
> **Repo Baseline:** `devRIKU/windows-intelligence` ([README.md](file:///home/antigravity/devRIKU/windows-intelligence/README.md), Rust/Cargo [.gitignore](file:///home/antigravity/devRIKU/windows-intelligence/.gitignore)).  
> **Planning Pipeline:** `os-architect` + `product-ux-designer` + `systems-planner` → adversarial review by `design-critic` (**Verdict: `Needs Redesign` → Unified & Trimmed below**).

---

## 1. Core Thesis & Non-Negotiables

Intelligence sits **quietly inside Windows 11** like spell-check or Quick Settings—never as a prominent hub competing for screen space.

- **Idle footprint:** One `16 × 16` monochrome tray glyph. Zero floating orbs, zero startup dashboards, zero edge rails, zero default-ON popups on copy.
- **Control Center:** Compact anchored Acrylic flyout (`360 × ~400` DIPs, no scrollbars at 100–150% DPI) solely for ambient toggles, active compute status, current-app rule, panic pause, and quick launchers.
- **Chat Center:** Standard resizable WinUI 3 window (closed by default, remembers bounds, Snap Layouts compatible) containing **Chat**, **all AI Summaries**, and **all AI Stats** in 3 mutually exclusive tabs (`Ctrl+1 / 2 / 3`).
- **Settings Window:** Cold native window opened via `⚙` or tray menu for model selection, BYOK keys, hotkey rebinding, retention, plain activity log, and data deletion—keeping Control Center spotless.

---

## 2. Critic Scorecard (Initial Drafts Before Revision)

| Dimension | Score | Key Finding from `design-critic` |
|---|---:|---|
| Subtlety & Anti-Hub Discipline | **5/10** | Default-ON Clipboard Whisper, daily digest toasts, docked edge drawer, and Audit/Retention pages inside Control Center sabotaged pull-first restraint. |
| Simplicity & Sleekness | **3/10** | 9 crates, 5 processes, 10 Explorer verbs, 5 ONNX EPs + llama.cpp + Ollama, 29-col stats, TPM split-key, and hash-chained logs caused severe v1 bloat. |
| OS-Wide Integration Depth | **6/10** | Good Win11 instincts undercut by in-proc Explorer DLL risk, lossy `Ctrl+C` clipboard fallback, and Game Bar / AltGr / IDE hotkey collisions. |
| Control Center + Chat Center Balance | **4/10** | Ambiguous `Flush`, `Audit Log`, `Capture Region`, and `Screen Read` blurred boundaries across surfaces. |
| Privacy & User Trust | **4/10** | Whisper announcing "API key detected" leaks on screen-shares; `Screen Read` triggers Recall stigma; `TOP APPS` feels like surveillance; column-DPAPI broke FTS5. |
| Windows Engineering Reliability | **3/10** | Showstoppers: Rust `cdylib` inside `explorer.exe`, premature .NET 8 WinUI 3 Native AOT, `SQLite3MC + static sqlite-vec` linkage friction, over-restricted GPU token. |
| Performance / Battery Hygiene | **5/10** | Unrealistic `35–60 MB` WinUI 3 claim, 10-min exit causing ~1s cold starts, and bogus `0.4 GB` idle readout for `Phi-3.5-mini`. |
| Roadmap Realism | **2/10** | Initial roadmap packed 12–18 months of platform work into v1 without an architecture freeze. |

---

## 3. Unified Process Architecture (Post-Critique)

```mermaid
flowchart LR
    subgraph OS["Windows 11 Surfaces"]
        EXP["explorer.exe (zero injected DLLs)"]
        TRAY["System Tray & Taskbar"]
        HK["RegisterHotKey & UIA"]
        CLIP["WM_CLIPBOARDUPDATE (silent)"]
    end

    DAEMON["wi-daemon.exe (Rust, Always-On, <20 MB)"]
    UI["wi-shell-ui.exe (.NET 8 WinUI 3 R2R)"]
    INFER["wi-infer.exe (Lazy SLM Sidecar, Job Object)"]
    DB[("vault.db (SQLite3MC + FTS5, DPAPI key)")]
    VAULT[("Windows PasswordVault (BYOK keys)")]
    CLOUD["Cloud BYOK (Opt-In Only)"]

    EXP -- "Out-of-proc COM ExeServer (IExplorerCommand)" --> DAEMON
    TRAY & HK & CLIP --> DAEMON
    DAEMON <-->|"Named Pipe JSON-RPC 2.0 (User SID DACL)"| UI
    DAEMON <-->|"Loopback + Bearer Token"| INFER
    DAEMON --> DB
    DAEMON --> VAULT
    DAEMON -- "Hard Local-Only Egress Gate" --> CLOUD
```

| Process | Stack & Hosting | Lifecycle & Honest RAM Target | Responsibilities |
|---|---|---|---|
| **`wi-daemon.exe`** | Rust (`windows-rs` + `tokio`), Medium IL | Always-on at login · **12–20 MB idle**, `<0.1%` CPU | Tray icon (`Shell_NotifyIconW` v4 + `TaskbarCreated`), global hotkeys, silent secret-scrubbed clipboard listener, UIA reader, privacy/redaction gate, SQLite3MC + FTS5 DB, cloud HTTP gate, scheduler, **and warm out-of-proc COM `IExplorerCommand` server** (single-instance mutex handles `-Embedding` activation with zero cold-start menu stall and zero DLL in `explorer.exe`). |
| **`wi-shell-ui.exe`** | C# / .NET 8 WinUI 3 (**ReadyToRun**, *no Native AOT in v1*) | Resident warm/hidden by default (**100–160 MB realistic**), or opt-in Low-RAM lazy launch | Hosts Quick Pill, Control Center flyout, Chat Center window, and cold Settings window. **Zero outbound internet capability**; Markdown renderer blocks remote images and sanitizes dangerous URI schemes (`cmd:`, `file:`, `powershell:`, `ms-settings:`). |
| **`wi-infer.exe`** | Lazy sidecar (`llama.cpp` server, Vulkan/CPU fallback — **one** local engine in v1) | Spawned on first local SLM request; killed after **5 min AC / 90 s battery / fullscreen / lock / low-RAM** · **0 MB idle** | Normal user token (avoids GPU/driver `E_ACCESSDENIED` under restricted tokens) inside a Job Object (`KILL_ON_JOB_CLOSE`). Binds strictly to `127.0.0.1` ephemeral port with bearer token. Optional user-installed Ollama URL supported over loopback only. |

**Contract Decisions Locked:**
- **IPC:** Single Named Pipe `\\.\pipe\wi-v1-<UserSIDHash>`, 4-byte LE length-prefixed **JSON-RPC 2.0** (`schemars` → generated C# DTOs). User-SID DACL + `PIPE_REJECT_REMOTE_CLIENTS` + peer PID image-path check. No `protoc`, no shared-memory `CreateFileMappingW`.
- **Packaging:** **Full-Trust MSIX (`runFullTrust`)** signed via Azure Trusted Signing. One atomic install, update, and uninstall path; native `Package Identity` for `IExplorerCommand` and `PasswordVault`. DB lives in `%LOCALAPPDATA%\Packages\<PFN>\LocalState\vault.db`. Dev builds run unpackaged with debug registration.
- **Database:** Whole-DB **SQLite3 Multiple Ciphers (ChaCha20-Poly1305) + FTS5** wrapped by user-scoped **DPAPI (`CryptProtectData`)**. `PRAGMA wal_checkpoint(TRUNCATE)` on lock/idle/exit to wipe WAL plaintext residue. **No static `sqlite-vec` C linking in v1** (optional future embeddings stored in an encrypted `BLOB` column and scanned in Rust).
- **Cross-Arch CI:** Compile-check both `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc` from Phase 0/1 (not delayed until Phase 4).

---

## 4. Key Contradictions Resolved

| Conflict | Initial Proposals | Final Ruling |
|---|---|---|
| **Clipboard push popup** | UX: default-ON Whisper (incl. secrets) · OS/Sys: zero push popups | **Zero popups on copy.** Secret hits are silently dropped; safe last copy appears quietly inside Control Center only when opened. |
| **Digest toast notifications** | UX: 18:00 toast · OS: silent grouped toast · Sys: 0 toasts | **0 toasts by default.** Summaries land quietly in Chat Center (`Ctrl+2`). |
| **Explorer COM hosting** | OS: out-of-proc `ExeServer` · Sys: in-proc Rust `cdylib` DLL | **Out-of-proc `ExeServer` hosted by warm `wi-daemon.exe`.** Never inject a DLL into `explorer.exe`. |
| **Explorer menu scope** | UX: 10 verbs + `IFileOperation` batch rename/organize · OS: 4 verbs | **4 safe verbs max** (`Summarize`, `Redact & Copy`, `Ask in Chat`, multi-select `Summarize Selected`). OneDrive placeholder check skips offline cloud files cleanly. |
| **DB encryption vs FTS5** | OS: column DPAPI + FTS5 (broken!) · Sys: whole-DB SQLite3MC + `sqlite-vec` | **Whole-DB SQLite3MC + FTS5** (no static `sqlite-vec` C build in v1). |
| **WinUI 3 runtime** | OS: .NET Native AOT + 10-min kill (`35–60 MB`) · Sys: .NET 8 JIT | **.NET 8 WinUI 3 ReadyToRun**, honest **100–160 MB** warm budget (opt-in Low-RAM mode). |
| **IPC wire format** | OS: Protobuf + shared mem · Sys: JSON-RPC 2.0 | **JSON-RPC 2.0** over Named Pipe with `schemars` codegen. |
| **Packaging** | OS: Sparse `.msix` · Sys: Full MSIX | **Full-Trust MSIX** for v1.0 (unpackaged dev launcher). |
| **Chat Center form factor** | UX: `420 epx` docked edge drawer · OS: standard resizable window | **Standard resizable WinUI 3 window** (closed by default, remembers bounds, Snap Layouts). |
| **Control Center bloat** | UX: `Screen Read`, `Flush` · Sys: Audit/Retention/Delete | **Minimalist toggle flyout only.** Move data/audit/retention/delete controls to cold `Settings` window. |
| **Stats honesty** | UX: `TOP APPS`, `~0.04 kWh`, `$5 cap` · Sys: honest open/copy heuristic | **8 honest counters max.** Drop `kWh`, hard `$` cap, and `TOP APPS` profiling. |
| **Global hotkeys** | Clashing `Win+Alt+I`, `Ctrl+Shift+Space`, AltGr `Ctrl+Alt+P` | **Unified conflict-checked map below** with startup detection & Settings rebinding. |

---

## 5. How Each Part Works (Step-by-Step)

### Global Hotkeys (Conflict-Checked at Startup)
| Action | Default Shortcut | Notes |
|---|---|---|
| Quick Pill (selection / ask) | `Win + Alt + Space` | Avoids VS Code/IME `Ctrl+Shift+Space`. Conflict warning + rebind if Game Bar/PowerToys holds it. |
| Control Center | `Win + Shift + I` | Pairs with `Win+Shift+S`. Checked via `RegisterHotKey` on startup. |
| Chat Center | `Win + Shift + C` | Rebindable if PowerToys Color Picker is installed. |
| Panic Pause Toggle | `Win + Shift + P` | Replaces international AltGr-breaking `Ctrl+Alt+P`. |
| Inside Chat Center | `Ctrl + 1 / 2 / 3` | Switch between `Chat`, `Summaries`, and `Stats`. |

### Surface Flows
1. **System Tray Glyph:** Monochrome `16 × 16` icon (subtle pause slash when paused, zero pulsing dots). Left-click → Control Center; right-click → `Chat Center`, `Summaries`, `Pause 1h`, `Settings`, `Quit`.
2. **Control Center (`360 × ~400` DIPs Acrylic flyout):**
   - Header: Status dot (`Ready` / `Paused` / `Local Only`), Panic Pause `[||]`, `⚙` Settings.
   - Honest compute line: e.g., `Local · Unloaded` or `Local · Phi-4-mini · 2.4 GB` (no fake `0.4 GB`).
   - 2×2 toggles: `Clipboard Assist`, `Explorer Menu`, `Auto-Summarize`, `Cloud Allowed`.
   - `THIS APP` segmented rule: `On | Ask | Off` for current foreground executable.
   - Silent last-clipboard micro-card (`Ask about clipboard →` — never pushes).
   - Footer: `Chat Center` button + `Summaries` link.
3. **Quick Pill (`Win + Alt + Space`):**
   - Queries focused element via UIA (`IUIAutomation2` on dedicated MTA thread, `200 ms` timeout). Skips password boxes, elevated windows (`TokenElevation` check), and terminals (`WindowsTerminal`, `cmd`, `powershell`, `pwsh`, `conhost`, `mintty`) for any clipboard fallback.
   - Shows compact input + 3 chips (`Summarize`, `Rewrite`, `Ask in Chat`).
   - Diff preview before replacement; `Accept` uses best-effort paste (`Ctrl+V` preserving native undo where supported) with copy-buffer fallback. `Esc` cancels and restores focus cleanly.
4. **File Explorer (`Windows Intelligence ▸`):**
   - Out-of-proc COM call hits warm `wi-daemon.exe`.
   - Single file: `Summarize`, `Redact & Copy`, `Ask in Chat`. Multi-select: `Summarize Selected`, `Ask in Chat`.
   - Checks `FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS` / `OFFLINE` so OneDrive cloud-only files are never silently downloaded.
5. **Clipboard Pipeline (Silent & Secret-Safe):**
   - `WM_CLIPBOARDUPDATE` checks `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory == 0`, `Clipboard Viewer Ignore`, and `CanUploadToCloudClipboard == 0` **before** reading payload.
   - In-memory Luhn + prefix + entropy secret detector drops secrets immediately with **zero DB write, zero cloud egress, and zero UI popup** (screen-share safe).
6. **Chat Center (Resizable WinUI 3 Window):**
   - **`Chat` (`Ctrl+1`):** Threads dropdown, **explicit removable context chip** (never hidden auto-context), safe Markdown renderer, `Local / Cloud` pill in composer.
   - **`Summaries` (`Ctrl+2`):** Filters (`Today | Files | Threads`), 3 summary types (`Daily Digest`, `File/Selection`, `Thread`), clickable source links, `Continue in Chat →`.
   - **`Stats` (`Ctrl+3`):** `7D | 30D | All Time`, 8 honest counters: requests (local/cloud), tokens in/out, summaries opened/copied, median latency, and **Est. Reading Time Saved** (counted *only* when user opens or copies a summary: `min(180, max(0, (words_in - words_out) / 220 * 60))`, formula shown in tooltip). Zero `kWh`, zero hard `$` cap, zero `TOP APPS` surveillance.
7. **Privacy & Local-Only Guarantee:**
   - When `Cloud Allowed` is OFF, `wi-daemon.exe` blocks non-loopback HTTP before DNS, `wi-infer.exe` binds `127.0.0.1` only, and `wi-shell-ui.exe` has zero outbound network code.
   - No model output can ever directly trigger file writes, renames, clipboard mutations, or shell commands without explicit user confirmation.

---

## 6. v1 Cut List (Explicitly Deferred)

- Clipboard Whisper floating popup & 18:00 Digest Toasts
- `Screen Read` toggle & continuous OCR (permanent cut — Recall stigma)
- `18 × 18` selection hover handle (hook/jank/AV risk)
- Docked `420 epx` edge drawer (`SHAppBarMessage`)
- Explorer `Batch Rename`, `Smart Organize`, `Compare With...`, `Extract Table CSV`, and `IFileOperation` sheet
- Control Center `Flush` button, Audit Log, Retention, and `Delete All Data` (moved to Settings)
- `UserNotificationListener` background ingestion (consent + OTP/2FA liability — v1.2)
- 5-EP ONNX bundling (QNN/OpenVINO/VitisAI/DirectML/CPU) & Ollama auto-management
- Static `sqlite-vec` C linkage, TPM Windows Hello split-key HKDF, SHA-256 hash-chained audit log, 29-column stats, `CreateFileMappingW` shared memory, separate Rust Direct2D pill process, `wi-eval`/fuzzing harness

---

## 7. Pruned Repository Layout

```text
windows-intelligence/
├── Cargo.toml                  # Workspace root
├── crates/
│   ├── wi-protocol/            # JSON-RPC 2.0 envelopes + schemars schema export
│   ├── wi-privacy/             # Denylist, secret scrubber, redaction, URI/MD sanitizer, kill switch
│   ├── wi-store/               # SQLite3MC (ChaCha20-Poly1305) + FTS5 + DPAPI + TTL + plain activity log
│   ├── wi-ai/                  # Tier 0 rules, single local SLM client (wi-infer), BYOK cloud client
│   └── wi-daemon/              # Tray, hotkeys, clipboard, UIA, Explorer COM ExeServer, IPC, scheduler
├── ui/
│   └── WiShellUi/              # .NET 8 WinUI 3 (R2R): QuickPill, ControlCenter, ChatCenter, Settings
└── packaging/
    └── msix/                   # Full-Trust MSIX manifest (IExplorerCommand, ComServer, signing)
```

---

## 8. Revised 4-Phase v1 Roadmap (~13–14 Weeks)

| Phase | Est. Duration | Deliverables & Verification Gate |
|---|---|---|
| **Phase 0: Freeze & Skeleton** | **1 week** | Lock JSON-RPC schema, MSIX manifest, hotkey table, and 5-crate workspace. Pure-Rust `wi-privacy` secret/redaction tests green. CI compiles both `x86_64` and `aarch64` Windows targets. |
| **Phase 1: Daemon, Store & Control Center** | **3 weeks** | `wi-daemon.exe` (tray + `TaskbarCreated`, conflict-checked hotkeys, silent clipboard scrubber, SQLite3MC+FTS5+DPAPI + `wal_checkpoint(TRUNCATE)`, Local-Only HTTP guard) + `WiShellUi` Control Center flyout & cold Settings window. **Gate:** wrong-key DB fails, 0 secret bytes stored, 0 packets when Local-Only ON. |
| **Phase 2: OS Integration** | **3 weeks** | Warm `wi-daemon.exe` out-of-proc `com:ExeServer` `IExplorerCommand` (4 safe verbs + OneDrive placeholder guard) + Quick Pill (`Win+Alt+Space`, UIA + safe-guarded paste-back, zero terminal/password clobbering). **Gate:** 24h Windows 11 soak test with 0 Explorer crashes and clean uninstall. |
| **Phase 3: AI & Chat Center** | **4 weeks** | Lazy `wi-infer.exe` sidecar (single local SLM runtime + Job Object + power/idle unload) + opt-in BYOK (`PasswordVault`) + Chat Center (`Chat` / `Summaries` / `Stats`, 3 summary kinds, 8 honest counters, safe Markdown). **Gate:** killing `wi-infer` recovers cleanly; unread digests log 0s time saved; no remote images load. |
| **Phase 4: Hardening & Signed MSIX** | **2–3 weeks** | Battery/RAM/cold-start profiling (`powercfg /energy`, WPR/WPA), hotkey conflict UX, Azure Trusted Signing, full MSIX install/upgrade/uninstall matrix (OneDrive, Game Bar, IME, European AltGr keyboards, high DPI, screen-share secret copy test). **Gate:** signed v1.0 release candidate clean in fresh VM. |

---

## 9. Open Decisions Before Starting Phase 0

1. **Single local SLM engine for `wi-infer.exe`:** `llama.cpp` sidecar (broadest GPU/Vulkan/CPU/model support today) vs ONNX Runtime GenAI (tighter Windows DirectML/NPU alignment). *Recommendation: `llama.cpp` sidecar first, behind a thin trait.*
2. **Default `wi-shell-ui.exe` residency:** Keep warm/hidden (~100–160 MB RAM, instant open) vs opt-in Low-RAM mode (~1s cold launch). *Recommendation: warm by default, toggle in Settings.*
3. **Notification Digesting timing:** Confirm keeping `UserNotificationListener` deferred to v1.2 so v1 ships cleanly without OTP/2FA privacy liability.
