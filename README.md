# windows-intelligence

Subtle, OS-native intelligence built for Windows 11 — zero prominent hub, zero idle noise, local-first by default.

## Architecture (Phase 0 Skeleton)

- **Control Center:** Compact anchored Acrylic flyout (`360 × ~400` DIPs) for toggles, local/cloud kill switch, panic pause, honest compute state, and per-app rule (`On | Ask | Off`).
- **Chat Center:** Standard resizable WinUI 3 window (closed by default) with **Chat**, **Summaries**, and **Stats** (`Ctrl+1 / 2 / 3`).
- **Quick Pill:** On-demand hotkey overlay (`Win+Alt+Space`) for UIA-aware rewrite, summarize, or hand-off to Chat.
- **File Explorer:** Warm out-of-proc COM `ExeServer` (`IExplorerCommand`) hosted by `wi-daemon.exe` — zero DLL injected into `explorer.exe`.

See [`docs/blueprint.md`](docs/blueprint.md) for the full approved multi-agent architecture and critique synthesis.

## Workspace Layout

| Path | Responsibility |
|---|---|
| `crates/wi-protocol` | JSON-RPC 2.0 wire types, 4-byte LE framing, conflict-checked hotkey map, `export-schemas` CLI |
| `crates/wi-privacy` | Secret/PII detector (prefix, PEM, JWT, Luhn, entropy), app denylist, kill switch, Unicode/Markdown/URI sanitizer |
| `crates/wi-store` | Encrypted SQLite3MC + FTS5 schema DDL, `VaultStore` trait, 8-counter honest stats, `MemoryStore` for tests |
| `crates/wi-ai` | Tier 0 deterministic classifier, `SlmBackend` trait (`llama.cpp` sidecar first), hard local-only egress guard |
| `crates/wi-daemon` | Daemon skeleton, named-pipe path helper, JSON-RPC router, platform boundary traits |
| `ui/WiShellUi` | .NET 8 WinUI 3 (ReadyToRun) shell skeleton |
| `packaging/msix` | Full-Trust MSIX manifest (`runFullTrust`, `com:ExeServer`, `IExplorerCommand`) |

## Quick Verification

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p wi-protocol --bin export-schemas
```

## Releases

Push a version tag (for example `v0.1.0`) or manually run the **Release** workflow (`workflow_dispatch`) to build and publish native Windows release executables to GitHub Releases:

- `wi-daemon-x86_64-pc-windows-msvc.exe` (built on `windows-latest`)
- `wi-daemon-aarch64-pc-windows-msvc.exe` (built on `windows-11-arm`)
- `SHA256SUMS.txt`

## Status

Currently in **v0.2 — Functional Portable Build**:
- [x] Unified architecture & design-critic review complete
- [x] 5-crate Rust workspace + `wi-privacy` engine + schemas + MSIX manifest + dual-OS CI/Release
- [x] Double-click standalone Windows 11 desktop app (`Control Center`, `Chat Center` with `Chat / Summaries / Stats / Settings`, `Quick Pill`, system tray, global hotkeys, silent secret-scrubbed clipboard actions, offline Tier 0 transforms, file summarization, loopback Ollama & opt-in BYOK cloud)
- [ ] Phase 1b: Replace `FileStore` with whole-DB SQLite3MC + DPAPI keystore
- [ ] Phase 2: Packaged out-of-proc `IExplorerCommand` shell menu + UIA selection capture
- [ ] Phase 3: Managed lazy `wi-infer.exe` (`llama.cpp` sidecar)
- [ ] Phase 4: Profiling, Azure Trusted Signing, full MSIX QA matrix