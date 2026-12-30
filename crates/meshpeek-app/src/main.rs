//! MeshPeek: fast viewer for STL, OBJ, PLY, 3MF, Lychee `.lys`, CHITUBOX `.chitubox`, `.ctp` and `.ctb`, RuneBrace `.ags` and DragonFruit `.voxl` files.
//!
//!     meshpeek [--cpu] [files...]
//!
//! `--thumbnails replace|restore|notify` (Windows) is for the installer: MeshPeek takes over other programs' Explorer
//! thumbnails, gives them back, or just tells Explorer about a change, and quits.
//!
//! `--cpu` forces the software renderer (WARP on Windows, lavapipe/llvmpipe on Linux).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")] // no console window in release builds

mod app;
mod arrange;
mod browser;
mod help;
mod loading;
mod preferences;
mod settings;
mod sources;
mod spacemouse;
mod unpacked;
mod updates;
mod viewport;

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use meshpeek_render::wgpu;

fn main() -> eframe::Result {
    env_logger::init();
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some("--thumbnails") {
        use meshpeek_thumbs::register;
        let done = match std::env::args().nth(2).as_deref() {
            Some("replace") => register::replace(),
            Some("restore") => register::restore(),
            _ => {
                register::notify();
                Ok(())
            }
        };
        std::process::exit(done.is_err() as i32);
    }
    let mut cpu = false;
    let mut files = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--cpu" => cpu = true,
            _ => files.push(PathBuf::from(arg)),
        }
    }

    // Parsing runs on rayon threads; their default 2 MB stack overflows on big files in debug builds.
    let _ = rayon::ThreadPoolBuilder::new().stack_size(loading::LOAD_STACK).build_global();

    let setup = WgpuSetupCreateNew {
        // Ask for everything the adapter offers: large buffers for big models, and line drawing for wireframe.
        device_descriptor: Arc::new(|adapter| wgpu::DeviceDescriptor {
            label: Some("meshpeek"),
            required_features: adapter.features() & wgpu::Features::POLYGON_MODE_LINE,
            required_limits: adapter.limits(),
            ..Default::default()
        }),
        native_adapter_selector: cpu.then(|| {
            Arc::new(|adapters: &[wgpu::Adapter], _surface: Option<&wgpu::Surface<'_>>| {
                adapters
                    .iter()
                    .find(|a| a.get_info().device_type == wgpu::DeviceType::Cpu)
                    .cloned()
                    .ok_or_else(|| "no software renderer found (on Linux, install mesa-vulkan-drivers)".to_string())
            }) as eframe::egui_wgpu::NativeAdapterSelectorMethod
        }),
        ..Default::default()
    };
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title(concat!("MeshPeek ", env!("CARGO_PKG_VERSION")))
        .with_inner_size([1400.0, 900.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = image::load_from_memory(include_bytes!("../assets/icon.png")) {
        let icon = icon.to_rgba8();
        let (width, height) = icon.dimensions();
        viewport = viewport.with_icon(eframe::egui::IconData { rgba: icon.into_raw(), width, height });
    }
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: WgpuConfiguration { wgpu_setup: WgpuSetup::CreateNew(setup), ..Default::default() },
        ..Default::default()
    };
    eframe::run_native("MeshPeek", options, Box::new(|cc| Ok(Box::new(app::MeshPeekApp::new(cc, files)))))
}
