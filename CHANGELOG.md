# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com),
and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

### Fixed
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
