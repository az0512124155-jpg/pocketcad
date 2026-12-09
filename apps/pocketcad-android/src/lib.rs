//! PocketCAD as a native Android app, without a WebView.
//!
//! Android's NativeActivity (`android-native`) loads this library and calls [`android_main`],
//! which runs eframe (winit + wgpu on Vulkan, else OpenGL ES) with the same `SolveApp` the desktop
//! and browser apps use: the engine, sketches, history and import/export are SolidCraft's.
//!
//! On other targets the crate is empty, so `cargo check --workspace` keeps working there.
#![cfg(target_os = "android")]

mod save_path;

use std::path::PathBuf;

use eframe::egui;
use solidcraft_engine::Session;
use solidcraft_ui_egui::{FilePickerFuture, Services, SolveApp};
use winit::platform::android::activity::AndroidApp;

/// The 3D view's depth buffer, as the browser app has it (`apps/solidcraft-web`).
const DEPTH_BITS: u8 = 32;

/// Called by NativeActivity once the library is loaded.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("PocketCAD"));
    solidcraft_ui_egui::i18n::install();
    solidcraft_look::install_tables();
    solidcraft_ui_egui::workspace::install_tabs();
    solidcraft_ui_egui::navigation_slots::install();
    // Settings live in the app's private folder; saved designs and exports in its own folder on
    // the shared storage (Android/data/<package>/files/PocketCAD), which a computer sees over USB.
    let data = app.internal_data_path().filter(|path| path.is_absolute());
    let files =
        app.external_data_path().into_iter().chain(data.clone()).filter(|path| path.is_absolute()).map(|path| path.join("PocketCAD")).collect();
    let mut options = eframe::NativeOptions { android_app: Some(app), depth_buffer: 0, ..Default::default() };
    options.persistence_path = data.map(|d| d.join("app.ron"));
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut options.wgpu_options.wgpu_setup {
        create.instance_descriptor.backends = eframe::wgpu::Backends::VULKAN | eframe::wgpu::Backends::GL;
        let base = create.device_descriptor.clone();
        create.device_descriptor = std::sync::Arc::new(move |adapter| solidcraft_viewport_gpu::window_device_request(adapter, base(adapter)));
    }
    let started = eframe::run_native("PocketCAD", options, Box::new(move |cc| Ok(Box::new(Pocket::new(cc, files)) as Box<dyn eframe::App>)));
    if let Err(e) = started {
        log::error!("PocketCAD could not start: {e}");
    }
}

struct Pocket {
    app: SolveApp,
}

impl Pocket {
    fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>) -> Self {
        solidcraft_ui_egui::install_logic_input_guard(&cc.egui_ctx);
        solidcraft_ui_egui::fonts::setup_fonts(&cc.egui_ctx);
        let mut services = Services::default();
        // No file dialog on Android yet (task E): Save and Export write into the app's folder.
        if !files.is_empty() {
            services.pick_save = Some(Box::new(move |name: &str, _exts: &[&str]| -> FilePickerFuture {
                for dir in &files {
                    match save_path::choose(dir, name) {
                        Ok(path) => return Box::pin(std::future::ready(Some(path))),
                        Err(e) => log::error!("PocketCAD: cannot choose a save path in {}: {e}", dir.display()),
                    }
                }
                Box::pin(std::future::ready(None))
            }));
        }
        let mut app = SolveApp::new(Session::default(), services);
        if let Some(prefs) = cc.storage.and_then(|s| solidcraft_ui_egui::prefs::stored(|k| s.get_string(k))) {
            app.load_prefs(&prefs);
        }
        match &cc.wgpu_render_state {
            Some(rs) => install_viewport(&mut app, rs),
            None => solidcraft_ui_egui::gpu::install_cpu_picture_renderer(),
        }
        // The empty design takes Units of new designs, as in the other apps.
        solidcraft_ui_egui::prefs::apply_new_design(&mut app);
        Self { app }
    }
}

/// The 3D view on the window's device, as the browser app sets it up.
fn install_viewport(app: &mut SolveApp, rs: &eframe::egui_wgpu::RenderState) {
    solidcraft_ui_egui::gpu::log_window_errors(rs);
    let _ = solidcraft_ui_egui::gpu::watch_window(rs, 1);
    solidcraft_ui_egui::gpu::install_picture_renderer(rs);
    let backend = rs.adapter.get_info().backend;
    let depth = eframe::egui_wgpu::depth_format_from_bits(DEPTH_BITS, 0);
    let supported = solidcraft_ui_egui::gpu::supported_msaa_samples(&rs.adapter, &rs.device, rs.target_format, depth);
    let requested = solidcraft_ui_egui::gpu::scene_samples(backend, app.preferences.msaa, &supported);
    let drawn = app.set_wgpu_split(rs, DEPTH_BITS, 0, requested);
    app.msaa_supported = solidcraft_ui_egui::gpu::scene_sample_choices(backend, supported);
    log::info!("PocketCAD graphics: {backend:?}, MSAA {drawn}x");
}

impl eframe::App for Pocket {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.app.logic(ctx);
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        cancel_touch_pointer(ctx, raw);
        self.app.raw_input_hook(raw);
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui);
        self.app.retain_view_pictures(frame.wgpu_render_state());
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(solidcraft_ui_egui::prefs::STORAGE_KEY, self.app.prefs());
    }
}

/// egui-winit translates a cancelled primary touch into PointerGone, which leaves the
/// primary button pressed. Clear it without synthesizing a release that could click a tool.
fn cancel_touch_pointer(ctx: &egui::Context, raw: &mut egui::RawInput) {
    let Some(cancel) = raw
        .events
        .windows(2)
        .rposition(|events| matches!(events, [egui::Event::Touch { phase: egui::TouchPhase::Cancel, .. }, egui::Event::PointerGone]))
    else {
        return;
    };
    ctx.input_mut(|input| input.pointer = egui::PointerState::default());
    // Keep touch events for navigation and preserve any fresh pointer press after cancellation.
    let after_cancel = raw.events.split_off(cancel + 1);
    raw.events.retain(|event| !matches!(event, egui::Event::PointerMoved(_) | egui::Event::PointerButton { .. }));
    raw.events.extend(after_cancel);
}
