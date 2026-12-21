# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com),
and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [1.2.2] - 2026-12-21

### Fixed
- Linux builds need only glibc 2.28, so the tar.gz, AppImage and Flatpak binary run on older and non-rolling distros (they asked for glibc 2.43).
- Images and other files on drives mounted from Windows (NTFS, FAT, exFAT) were treated as programs because every file there looks executable, so opening them failed with "Exec format error". Only real binaries and #! scripts are run now.

## [1.2.1] - 2026-12-20

### Added
- Run programs: double-click an executable (Linux: any file with the execute bit, AppImages, scripts) to run it, or right-click → Run / Run in Terminal. The terminal stays open after the program exits.
- System accent color on Linux, read from the desktop (portal, KDE or GNOME).

### Fixed
- Open With on Linux always said no apps were found. It also works now without xdg-utils, inside the Flatpak and for related file types.
- Automatic theme on Linux now follows the desktop's dark/light setting (portal, GNOME, GTK settings, KDE), including Hyprland and Sway, and updates live.
- Dragging the window by the title bar sometimes failed on the second try.

## [1.2.0] - 2026-12-16

### Added
- Right-click a folder → Open in Terminal.
- Compress (to .zip) and Extract Here for zip, tar, gz, bz2, xz, zst, 7z and rar, using the system's own tools.
- Open With: the apps for the file's type on Linux (with Set as Default); the system "Open with" dialog on Windows.
- Scripts menu: runs your own scripts on the selected items. On Linux it also reads Nautilus's scripts folder, so existing Nautilus scripts work.
- Drag with Ctrl+Shift to create symbolic links (also in the same folder); drag an archive with Alt to extract it there.
- Use system title bar: native GNOME/KDE window decorations (on by default on Linux).
- AppImage and Flatpak downloads for Linux.

### Fixed
- Inside the Flatpak, terminals, archivers, scripts and xdg-mime run on the host.

## [1.1.0] - 2026-12-08

### Added
- Move to → Choose Folder…: a minimal folder picker to move items anywhere.
- Release files are scanned on VirusTotal (when the VT_API_KEY secret is set).
- Tabs: Ctrl+T, Ctrl+W, Ctrl+Tab, middle-click or "Open in New Tab"; the tab strip only appears with two or more tabs.
- A window opened with Win+E (or a second launch) comes to the front, even when everything is minimized.
- Undo / redo for move, copy, paste, rename, new folder and Move to Trash (Ctrl+Z / Ctrl+Y).
- Cut, copy and paste work with Explorer in both directions (system file clipboard).
- Drag animation: dragged items fly to the pointer and stack with a count badge.
- "Show hidden files" in Settings → Views.
- Rubber-band selection: press on empty space and drag to select several items.
- The top address bar can be hidden; Memory use setting (Low / Normal / High).
- Window size when opening: remember the last size, a fixed size, or maximized (Settings → Appearance).

### Changed
- Faster: startup 268 → 204 ms, opening a 17 000-item folder 62 → 41 ms, sorting 6× faster, less RAM (see README → Performance).
- Settings → Appearance and Views reorganized into consistent groups (Theme, Window, Layout, Tabs / View, Sizes, Content, Order).
- File operations run in the background; moved or deleted items disappear instantly.
- Ctrl + mouse wheel jumps between sizes instantly, like Explorer (smooth zoom is optional in Appearance).
- Back / Forward show the folder instantly from memory, then refresh it.
- Minimized windows no longer draw anything, so many open windows stay light.

### Fixed
- Ctrl+V did nothing after Ctrl+X / Ctrl+C when the clipboard held no text.
- Windows opened later showed black corners instead of transparent ones.
- Windows opened while Nautix was already running showed a second, darker border around the rounded corners.
- Settings now opens in the window it was requested from (it used to open only in the first window, even when minimized).

## [1.0.0] - 2026-11-29

First public release.

### Added
- Finder-style window: borderless, rounded corners, sidebar, toolbar, path and status bars.
- Window buttons in macOS, Windows or GNOME style, on the left or the right.
- Icons, List and Thumbnails views; image previews; Ctrl + mouse wheel to resize items.
- "This PC" with drive capacity bars (green / orange / red).
- Explorer-style address bar with clickable breadcrumbs and recent-folder history.
- System icon theme (Windows Shell icons) or built-in icons.
- Selection mode with checks that persist across folders; Move to, Move to Trash and New Folder with Items.
- Drag and drop to move files into folders and sidebar places (Ctrl to copy), and to copy files in from other apps.
- Properties for files, folders and drives, with background folder size and the native Windows dialog.
- Space bar preview through QuickLook, following the selection, with a built-in fallback.
- Drag and drop to reorder sidebar favorites.
- Settings window: general, appearance, views, performance, privacy & security.
- English and Spanish, detected from the system language.
- Multiple windows in one process (Ctrl+N, or launching Nautix again).
- Optional default file manager registration (folders, drives and Win+E).
- OpenGL renderer by default; tuned Vulkan renderer as an option.
- Confirmation before opening programs; protection against spoofed file names.
- Linux package with a desktop entry, icon and per-user installer.
