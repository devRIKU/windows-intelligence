# WiShellUi (.NET 8 WinUI 3 ReadyToRun)

Thin native Windows 11 UI host communicating exclusively with `wi-daemon.exe` over `\\.\pipe\wi-v1-<UserSIDHash>` (JSON-RPC 2.0, generated from `../../schemas/*.schema.json`).

- **No Native AOT in v1** (avoids CsWinRT/XAML trimming breakage).
- **Residency:** Warm/hidden by default (~100–160 MB realistic) for instant flyout open; opt-in Low-RAM mode tears down on idle.
- **Zero outbound network sockets:** Markdown renderer strips remote images and allows only safe links (`https:`, `http:`, `mailto:`).

## Surfaces (Built in Phases 1–3)
1. **Control Center** (`360 × ~400` DIPs Desktop Acrylic flyout) — Status, Panic Pause, honest compute line, 2×2 toggles, `THIS APP` rule, silent last-clipboard card, launchers.
2. **Quick Pill** (`Win+Alt+Space`) — Selection prompt + 3 chips + diff preview (`Esc` cancels).
3. **Chat Center** (standard resizable WinUI 3 window, closed by default) — `Chat` (`Ctrl+1`), `Summaries` (`Ctrl+2`), `Stats` (`Ctrl+3`).
4. **Settings** (cold window) — Model selector, BYOK keys (`PasswordVault`), hotkey rebinding, denylist, retention, plain activity log, Delete All Data.
