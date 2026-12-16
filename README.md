<p align="center">
  <img src="assets/logo.png" width="128" alt="Nautix logo">
</p>

<h1 align="center">Nautix</h1>

<p align="center">
  A fast, lightweight Finder-style file manager for Windows and Linux, written in Rust.<br>
  One small executable, no installer, ~86 MB of RAM, opens in about 0.2 s.
</p>

<p align="center">
  <a href="https://github.com/xXKuroiKenshiXx/Nautix/actions/workflows/ci.yml"><img src="https://github.com/xXKuroiKenshiXx/Nautix/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPLv3-blue.svg" alt="License: GPL v3"></a>
  <a href="https://github.com/xXKuroiKenshiXx/Nautix/releases/latest"><img src="https://img.shields.io/github/v/release/xXKuroiKenshiXx/Nautix" alt="Latest release"></a>
</p>

<p align="center">
  <img src="assets/screenshot.png" alt="Nautix showing a folder in Icons view" width="860">
</p>

## Features

- Finder-style window with sidebar, traffic lights and rounded corners (light and dark).
- **Icons**, **List** and **Thumbnails** views, with real image previews.
- **This PC**: every drive with a capacity bar (green, orange when filling up, red when almost full).
- Explorer-style **address bar**: click a folder in the path, or click the empty part to type a path and pick from recent folders.
- **System icons** (the same as Windows Explorer) or Nautix's own icons.
- **Space bar preview** through [QuickLook](https://github.com/QL-Win/QuickLook) (follows the selection with the arrow keys), or a built-in preview.
- **Properties** for files, folders and drives (folder size is computed in the background), plus the native Windows Properties dialog.
- **Drag and drop** files onto folders or sidebar places to move them (hold Ctrl to copy); drop files from Explorer to copy them in.
- **Selection mode**: tap items to check them, change folders and keep checking — then delete them, move them to a favorite, or into a new folder in one go.
- Drag and drop to **reorder the sidebar** favorites.
- **Compress** and **Extract Here** (zip, tar, gz, bz2, xz, zst, 7z, rar) with the system's own tools; drag an archive with **Alt** to extract it where you drop it.
- **Open With** any app for the file's type, and set the default one (Windows shows its own "Open with" dialog).
- **Scripts** menu for your own scripts; on Linux it reads Nautilus's scripts folder too, so existing scripts just work.
- Drag with **Ctrl+Shift** to create symbolic links; right-click a folder → **Open in Terminal**.
- On Linux, the desktop's own **title bar** (GNOME, KDE) by default, or Nautix's own.
- Window buttons in **macOS, Windows or GNOME** style, on the left or the right.
- Multiple windows in **one process**: five windows use ~123 MB instead of ~536 MB.
- English and Spanish, picked automatically from the system language.
- Can be set as the **default file manager** (folders, drives and Win+E) — and turned off again.
- Asks before opening programs, and flags file names that disguise their extension.
- No network access, no telemetry.

## Download

Get the latest build from [Releases](https://github.com/xXKuroiKenshiXx/Nautix/releases/latest). Each file has a `.sha256` checksum next to it.

- **Windows 10/11:** `nautix-windows-x64.exe` — just run it.
- **Linux (x64):** `nautix-linux-x64.tar.gz` — extract it and run `./install.sh` to add Nautix to your app menu
  (installs to `~/.local`, no root needed), or run `./nautix` directly.
- **Linux AppImage:** `nautix-linux-x64.AppImage` — `chmod +x` it and run it.
- **Linux Flatpak:** `nautix-linux-x64.flatpak` — `flatpak install --user nautix-linux-x64.flatpak`.

## Build from source

```
cargo build --release      # -> target/release/nautix(.exe)
```

Linux needs: `libxkbcommon-dev libwayland-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev`.

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+N | New window |
| Ctrl+T / Ctrl+W | New tab / close tab (or window) |
| Ctrl+Tab / Ctrl+Shift+Tab | Next / previous tab |
| Middle-click a folder | Open it in a new tab |
| Alt+← / Alt+→ / Alt+↑ / Backspace | Back / forward / parent folder |
| Ctrl+L or Alt+D | Edit the address |
| Ctrl+F (or just type) | Search in this folder |
| Ctrl+1 / Ctrl+2 / Ctrl+3 | Icons / List / Thumbnails |
| Ctrl + mouse wheel, Ctrl+ + / Ctrl+ − | Bigger / smaller items |
| Ctrl+Shift+N | New folder |
| Space | Preview (QuickLook or built-in) |
| Alt+Enter or Ctrl+I | Properties |
| F2 / Delete | Rename / move to Trash |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste (also with Explorer) |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+H | Show hidden files |
| Esc (selection mode) | Uncheck everything |
| Ctrl+, | Settings |

## Code map

Read in this order. `core/` never draws; `ui/` never touches the disk directly — it emits `Action`s that `core::browser` executes.

| File | Responsibility |
|---|---|
| `src/main.rs` | Entry point: single-instance hand-off, renderer choice. |
| `src/app.rs` | Shared state + window manager (all windows live in one process). |
| `src/core/browser.rs` | Per-window state: location, history, selection, and every `Action`. |
| `src/core/fsops.rs` | Listing, sorting, copy/paste, name validation, formatting. |
| `src/core/volumes.rs` | Drives and capacity for "This PC" (Win32 / `statvfs`). |
| `src/core/thumbs.rs` | Image thumbnails: worker threads, limits, bounded cache. |
| `src/core/settings.rs` | Preferences file (`key=value`, every value clamped). |
| `src/core/i18n.rs` | English / Spanish, auto-detected from the OS. |
| `src/core/props.rs` | Properties and background folder-size scan. |
| `src/core/quicklook.rs` | Talks to QuickLook over its per-user named pipe. |
| `src/core/ops.rs` | Background file operations with undo / redo. |
| `src/core/osclip.rs` | System file clipboard (CF_HDROP), shared with Explorer. |
| `src/core/ipc.rs` | Hands extra launches to the running instance. |
| `src/core/sysicons.rs` | System icon theme (Windows Shell icons, cached per type). |
| `src/core/integration.rs` | Default file manager registration (HKCU / xdg-mime). |
| `src/ui/mod.rs` | Draws one window; keyboard and Ctrl+wheel input. |
| `src/ui/chrome.rs` | Sidebar, toolbar, path/status bars, traffic lights, resizing. |
| `src/ui/views.rs` | Icons, List, Thumbnails, This PC. |
| `src/ui/dialogs.rs` | New folder, rename, run confirmation, about, toasts. |
| `src/ui/prefs.rs` | Settings window. |
| `src/ui/widgets.rs`, `icons.rs`, `theme.rs` | Controls, vector icons, colours/fonts. |
| `src/logo.rs`, `build.rs` | Procedural logo; embeds the `.exe` icon. |

To add a language: add a `Lang` variant and a table in `core/i18n.rs`.
To add an action: add an `Action` variant, handle it in `Browser::apply`, emit it from the UI.

## Performance (Windows 11, RTX 3090 Ti, release build, medians)

| | Before tuning | Now |
|---|---|---|
| Cold start to window (folder with 17 411 items) | 268 ms | **204 ms** |
| New window (second launch / Win+E) | 63 ms | **≈47 ms** |
| Open WinSxS (17 411 items: list + sort) | 62.5 ms | **40.8 ms** |
| Sort WinSxS | 45.2 ms | **7.7 ms** |
| List System32 (5 044 items) | 4.4 ms | **3.8 ms** |
| RAM after start | 118 MB | **110 MB** |
| RAM with 8 windows | 347 MB | **331 MB** |

What made the difference, each measured before and after:

- **Allocation-free natural sort** (`fsops::natural_cmp`) and an unstable sort: 5.9× faster sorting.
- **Native listing** with `FindFirstFileExW` (basic info level, `FIND_FIRST_EX_LARGE_FETCH`), building entries straight from the listing.
- **Move, don't copy**: folders you leave move into the Back/Forward cache instead of being cloned.
- **Parallel startup**: fonts, sidebar places and the first folder are prepared on a thread while the GPU driver creates the window.
- **No vsync on OpenGL** with several windows (each one waited for vblank in turn).

Tried and rejected: **mimalloc** made listing 20–44 % faster but raised RAM from 110 to 151 MB.

Reproduce: `cargo run --release --features bench -- --bench` (listing, sorting, search, open folder).

OpenGL is the default; Vulkan is optional and tuned in `main.rs` (`lean_vulkan`) but uses more RAM.

## Security model

- **No network.** The only socket is a loopback-only (127.0.0.1) listener for the
  single-instance hand-off. It needs a random per-run token (kept in the user's
  private local-data folder, compared in constant time), reads at most 4 KiB
  with a 500 ms timeout, and its only command is "open a window at this existing folder".
- **Untrusted file content** is only parsed for thumbnails: the decoder is pure Rust
  (memory-safe), with dimension/allocation/file-size limits against decompression bombs.
  Each decode runs in `catch_unwind`, so a malformed file cannot crash the app.
- **Running programs** (`.exe .bat .ps1 .msi .lnk …`) asks first (Settings → Privacy & Security).
- **Spoofed names:** bidi-override and control characters are shown as `�`, and
  executables always show their extension.
- **Names** are validated as a single path component (no `/ \ ..`, no Windows reserved names),
  so rename/new folder cannot escape the current folder.
- **Copy** never follows symlinks/junctions; paste never overwrites (adds "copy").
- **Delete** goes to the system Trash.
- **No shell interpolation:** external programs are started with argument vectors.
- **Default file manager** writes only under `HKEY_CURRENT_USER\Software\Classes` (no admin),
  and turning it off removes exactly the keys it added.
- `unsafe` is limited to small, documented Win32/libc FFI calls (`volumes.rs`, `fsops.rs`, `i18n.rs`, `sysicons.rs`, `integration.rs`).

### About sandboxing

A file manager needs to read and write anywhere the user can, so an OS sandbox
(AppContainer, Flatpak with no filesystem access) would stop it from doing its job.
What Nautix does instead is keep the part that reads *content* — the image decoder —
memory-safe, size-limited and crash-isolated. A separate decoder process would
add RAM and complexity for little extra safety over that.

## License

[GPL-3.0-or-later](LICENSE). See [CONTRIBUTING.md](CONTRIBUTING.md) to help and [SECURITY.md](SECURITY.md) to report a vulnerability.
