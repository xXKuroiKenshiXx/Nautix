//! Core layer: file-system model and services. No drawing code lives here.
//!
//! - `browser`  — per-window navigation state (location, history, selection, actions).
//! - `fsops`    — directory listing, sorting, copy/paste, name validation, formatting.
//! - `volumes`  — drives / mounted volumes with capacity (for "This PC").
//! - `thumbs`   — sandboxed-in-thread image thumbnail decoding with a bounded cache.
//! - `settings` — persisted user preferences (plain `key=value` file).
//! - `i18n`     — UI translations (English / Spanish), auto-detected from the OS.
//! - `history`  — recently visited folders for the address bar.
//! - `props`    — file/folder properties and folder size scanning.
//! - `quicklook` — Space-bar preview through the QuickLook app.
//! - `ops`      — background file operations with undo / redo.
//! - `osclip`   — system clipboard for files (works with Explorer).
//! - `ipc`      — single-instance hand-off so extra windows share one process.
//! - `sysicons` — the OS icon theme (Windows Shell icons), cached per file type.
//! - `integration` — register Nautix as the default file manager.

pub mod browser;
pub mod extras;
pub mod fsops;
pub mod history;
pub mod i18n;
pub mod integration;
pub mod ipc;
pub mod keymap;
pub mod ops;
pub mod osclip;
pub mod props;
pub mod quicklook;
pub mod settings;
pub mod systheme;
pub mod sysicons;
pub mod thumbs;
pub mod volumes;
