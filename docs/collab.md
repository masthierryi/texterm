# Collaboration

Choose the workflow that matches how your team edits:

| Requirement | Mode | Guest needs local TeX? | Host must stay online? |
| --- | --- | --- | --- |
| Turn-based editing, minimal setup | **Cloud folder** | Yes | No |
| Parallel offline editing with merge and history | **Git** | Yes | No |
| Simultaneous real-time editing | **Online session (`texterm serve`)** | No (if `host-compile` is on) | Yes |

## Asynchronous — Cloud-synced folders (OneDrive / Dropbox / Google Drive / iCloud)

1. Share the project folder with collaborators and keep local sync enabled.
2. On Windows with OneDrive, mark the folder as **Always keep on this device** so cloud-only placeholders do not fail during compilation.
3. Keep builds out-of-source (default under `%LOCALAPPDATA%\texterm\build\<project_hash>\` on Windows) so `.aux`, `.log`, `.bcf`, `.bbl`, `.toc`, `.synctex.gz`, `.fmt`, and TikZ caches stay outside the synced folder.

> If the folder is synced across more than one computer and the same file is edited simultaneously, the cloud provider may create conflicting duplicate files or overwrite changes. For parallel or simultaneous editing, use **Git** or an **online session (`texterm serve`)**.

## Asynchronous — Git

1. Add generated outputs and local metadata to `.gitignore` (at minimum `<main>.pdf`, and `.texterm/` while session metadata resides inside the project folder) to avoid binary conflicts.
2. Standardize line endings with `.gitattributes` to avoid false LF/CRLF diffs across platforms.
3. Standard Git workflow (staging, commit, pull, push) is supported via `F10`. A simplified **Git Sync** mode (automatic pre-sync local snapshot via version history, merge-only flow without rebase, explicit conflict choices, and mutual exclusion while `texterm serve` is active) is **planned**.

## Online session (`texterm serve` + Tailscale)

Real-time editing over WebSocket using `yrs` CRDTs (one `yrs::Doc` per immutable `file_id`), with loopback or verified Tailscale binding (`--tailscale`), optional `--host-compile` PDF/SyncTeX streaming, and out-of-band margin comments anchored with `yrs::StickyIndex`.

- **Trust boundary:** `--host-compile` uses partial hardening (`-no-shell-escape`, `texmf.cnf` permanently blocked, `allow_latexmkrc = false` by default), not an OS sandbox. Use it only with trusted collaborators.
- **No third-party relay or web client:** guests run the same `texterm` build (with `pdfium.dll` beside `texterm.exe` on Windows).
- **Network setup:** install native OS Tailscale (on Windows, outside WSL), accept the host machine `Share` link, and restrict inbound access to TCP port `8420` via firewall or Tailscale ACLs/grants.

### Session metadata and cloud-folder isolation

- **Current behavior:** collaboration metadata (`collab_meta.json`) is stored inside `<project>/.texterm/collab/`. Do not run `texterm serve` while a cloud client is actively syncing that directory; pause cloud sync during the session, and keep guests in a separate empty local folder.
- **Planned metadata relocation:** move collaboration metadata out of the project directory into `%LOCALAPPDATA%\texterm\collab\<project_hash>\` (matching the existing `build\<project_hash>\` layout; an explicit `--data` CLI flag overrides the default), preventing cloud clients from syncing or corrupting session state.
- **Planned opt-in isolated session workspace:** when hosting a project whose path matches known cloud-sync locations (`OneDrive`, `Dropbox`, `Google Drive`, `iCloud`), offer an **opt-in** persistent working copy under `%LOCALAPPDATA%\texterm\sessions\<project_hash>\` (never `%TEMP%`). Before writing changes back to the original folder, `texterm` will record a recovery snapshot via local version history and verify SHA-256 hashes of every file against the session-start baseline, halting with a conflict prompt instead of silently overwriting externally modified files.