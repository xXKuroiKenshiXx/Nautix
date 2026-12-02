//! Nautix — a fast, lightweight Finder-style file manager for Windows and Linux.
//!
//! Layout of the code (read in this order):
//! - `main.rs` — process entry: single-instance hand-off and renderer choice.
//! - `app.rs`  — shared state and the window manager (all windows in one process).
//! - `core/`   — file-system model and services, no drawing code.
//! - `ui/`     — everything that draws or reads input.
//! - `logo.rs` — procedural app logo (also used by `build.rs` for the .exe icon).

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
#[cfg(feature = "bench")]
mod bench;
mod core;
mod logo;
mod ui;

use crate::core::settings::{RendererKind, Settings};
use std::path::PathBuf;

fn main() -> eframe::Result {
    #[cfg(feature = "bench")]
    if std::env::args().any(|a| a == "--bench") {
        bench::run();
        return Ok(());
    }
    crate::core::volumes::quiet_errors();
    let settings = Settings::load();
    let start = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_dir());

    // If Nautix is already running, ask it to open a window and exit:
    // every window then shares one process (and one GPU driver load).
    if settings.single_instance && crate::core::ipc::forward(start.as_deref()) {
        return Ok(());
    }

    let vulkan = settings.renderer == RendererKind::Vulkan;
    let options = eframe::NativeOptions {
        viewport: app::window_builder(&settings),
        renderer: if vulkan { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow },
        // Each window would wait for vblank in turn (N windows = 1/N frame rate).
        // Nautix only repaints on input, so no busy loop without vsync.
        vsync: vulkan && settings.vsync,
        multisampling: 0,
        depth_buffer: 0,
        stencil_buffer: 0,
        wgpu_options: lean_vulkan(settings.vsync),
        ..Default::default()
    };
    // Read fonts, build the sidebar and list the first folder while the GPU
    // context is created (startup goes from ~250 ms to ~190 ms).
    let preload = {
        let s = settings.clone();
        std::thread::spawn(move || app::preload(&s, start))
    };
    eframe::run_native(
        "Nautix",
        options,
        Box::new(move |cc| {
            let pre = preload.join().map_err(|_| "startup thread failed")?;
            Ok(Box::new(app::NautixApp::new(cc, settings, pre)))
        }),
    )
}

/// Vulkan setup tuned for a 2D app: Vulkan only (no DX12/GL probing), no debug
/// layers, small memory blocks, one frame in flight, and no third-party
/// overlay layers injected into the process.
fn lean_vulkan(vsync: bool) -> eframe::egui_wgpu::WgpuConfiguration {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
    use eframe::wgpu;
    if std::env::var_os("VK_LOADER_LAYERS_DISABLE").is_none() {
        std::env::set_var("VK_LOADER_LAYERS_DISABLE", "~implicit~");
    }
    let setup = WgpuSetupCreateNew {
        instance_descriptor: wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            flags: wgpu::InstanceFlags::empty(),
            backend_options: wgpu::BackendOptions::default(),
        },
        power_preference: wgpu::PowerPreference::HighPerformance,
        device_descriptor: std::sync::Arc::new(|_adapter| wgpu::DeviceDescriptor {
            label: Some("nautix"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits { max_texture_dimension_2d: 8192, ..wgpu::Limits::downlevel_defaults() },
            memory_hints: wgpu::MemoryHints::MemoryUsage,
        }),
        ..Default::default()
    };
    WgpuConfiguration {
        present_mode: if vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync },
        desired_maximum_frame_latency: Some(1),
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}
