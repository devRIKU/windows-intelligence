# Full-Trust MSIX Packaging

- Packaging mode: **Full-Trust MSIX (`runFullTrust`)** for v1.0 (atomic install, update, uninstall, and Package Identity for `IExplorerCommand` + `PasswordVault`).
- Database location at runtime: `%LOCALAPPDATA%\Packages\<PFN>\LocalState\vault.db`.
- Explorer integration: **Out-of-proc `com:ExeServer`** served by warm `wi-daemon.exe -Embedding`. Zero DLL is loaded inside `explorer.exe`.
- Signing: Azure Trusted Signing (SHA-256 + RFC 3161 timestamp) on all binaries and `.msix` in Phase 4.

## Before Production Release
1. Generate a permanent v4 GUID to replace placeholder CLSID `00000000-0000-0000-0000-000000000001`.
2. Replace `CN=devRIKU-DEV` with the verified Azure Trusted Signing subject DN.
3. Add PNG assets under `packaging/msix/Assets/` (`StoreLogo.png`, `Square44x44Logo.png`, `Square150x150Logo.png`).
