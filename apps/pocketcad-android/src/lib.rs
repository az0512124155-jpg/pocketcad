//! PocketCAD as a native Android app, without a WebView.
//!
//! Android's NativeActivity (`android/native`) loads this library and calls [`android_main`],
//! which runs eframe (winit + wgpu on Vulkan, else OpenGL ES) with the same `SolveApp` the desktop
//! and browser apps use: the engine, sketches, history and import/export are SolidCraft's.
//!
//! On other targets the crate is empty, so `cargo check --workspace` keeps working there.
#![cfg(target_os = "android")]

use std::cell::RefCell;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use eframe::egui;
use jni::JavaVM;
use jni::objects::{JObject, JString};
use jni::{jni_sig, jni_str};
use solidcraft_engine::Session;
use solidcraft_ui_egui::{FilePickerFuture, OpenFilter, Services, SolveApp};
use winit::platform::android::activity::AndroidApp;

mod http;
mod save_name;
mod touch;

/// The 3D view's depth buffer, as the browser app has it (`apps/solidcraft-web`).
const DEPTH_BITS: u8 = 32;

/// Called by NativeActivity once the library is loaded.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("PocketCAD"));
    log::info!("PocketCAD Android activity started");
    solidcraft_ui_egui::i18n::install();
    solidcraft_look::install_tables();
    solidcraft_ui_egui::workspace::install_tabs();
    solidcraft_ui_egui::navigation_slots::install();
    // Settings live in the app's private folder; saved designs and exports in its own folder on
    // the shared storage (Android/data/<package>/files/PocketCAD), which a computer sees over USB.
    let data = app.internal_data_path();
    let external = app.external_data_path();
    let files = external.iter().chain(data.iter().filter(|path| Some(*path) != external.as_ref())).map(|path| path.join("PocketCAD")).collect();
    let picker_app = app.clone();
    let mut options = eframe::NativeOptions { android_app: Some(app), depth_buffer: 0, ..Default::default() };
    options.persistence_path = data.map(|d| d.join("app.ron"));
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(create) = &mut options.wgpu_options.wgpu_setup {
        create.instance_descriptor.backends = eframe::wgpu::Backends::VULKAN | eframe::wgpu::Backends::GL;
        let base = create.device_descriptor.clone();
        create.device_descriptor = std::sync::Arc::new(move |adapter| solidcraft_viewport_gpu::window_device_request(adapter, base(adapter)));
    }
    let started =
        eframe::run_native("PocketCAD", options, Box::new(move |cc| Ok(Box::new(Pocket::new(cc, files, picker_app)) as Box<dyn eframe::App>)));
    if let Err(e) = started {
        log::error!("PocketCAD could not start: {e}");
    }
}

struct Pocket {
    window: AndroidApp,
    app: SolveApp,
    save_error: Rc<RefCell<Option<String>>>,
    /// The focused field for which the user has opened the soft keyboard.
    keyboard_field: Option<egui::Id>,
    /// A Back press routed to a transient surface must keep its matching release.
    dismissing: bool,
    /// Restore the normal click duration after egui consumes a delayed release.
    click_duration: Option<f64>,
    /// Initial insets may legitimately be zero on a decor-fitted device.
    frame_started: bool,
    /// The egui context, for the scale `repaint_on_window_event` reads touches at.
    ctx: egui::Context,
    /// The window's touches with their tool type, for the app's raw input stream.
    pointers: touch::PointerReader,
}

impl Pocket {
    fn new(cc: &eframe::CreationContext<'_>, files: Vec<PathBuf>, picker_app: AndroidApp) -> Self {
        solidcraft_ui_egui::install_logic_input_guard(&cc.egui_ctx);
        solidcraft_ui_egui::fonts::setup_fonts(&cc.egui_ctx);
        let mut services = Services::default();
        // Keep the editable working copy in app storage. Only completed saves and exports
        // can offer an independent copy through the Android picker.
        let files_app_data = picker_app.internal_data_path();
        let window = picker_app.clone();
        let save_app = picker_app.clone();
        let files_app = picker_app.clone();
        let files_ctx = cc.egui_ctx.clone();
        let receipt = picker_app.clone();
        services.file_copy = Some(Box::new(move |copy| {
            if launch_picker(&receipt, Picker::Copy(copy)).is_none() {
                log::warn!("Could not offer a copy of the saved file");
            }
        }));
        services.saved_files = Some(Box::new(move || -> Option<FilePickerFuture> {
            launch_picker(&files_app, Picker::Saved)?;
            Some(Box::pin(PickFuture { app: files_app.clone(), ctx: files_ctx.clone() }))
        }));
        let open_ctx = cc.egui_ctx.clone();
        services.agent_http = Some(Arc::new(http::agent_http));
        services.pick_open = Some(Box::new(move |_filters: &[OpenFilter]| -> FilePickerFuture {
            // shortcut: the picker ignores the extension filters and accepts any file, the app checks the type, a later pass can pass MIME types.
            if launch_picker(&picker_app, Picker::Open).is_none() {
                return Box::pin(std::future::ready(None));
            }
            Box::pin(PickFuture { app: picker_app.clone(), ctx: open_ctx.clone() })
        }));
        let save_error = Rc::new(RefCell::new(None));
        let picker_error = Rc::clone(&save_error);
        let ctx = cc.egui_ctx.clone();
        services.pick_save = Some(Box::new(move |name: &str, exts: &[&str]| -> FilePickerFuture {
            // A folder export has no file extension. Keep its existing folder naming rules.
            let folder = exts.is_empty();
            let dirs = files.clone();
            let error = Rc::clone(&picker_error);
            let ctx = ctx.clone();
            let host = save_app.clone();
            let suggestion = name.to_owned();
            Box::pin(async move {
                let chosen = if folder {
                    suggestion
                } else {
                    if launch_picker(&host, Picker::Name(&suggestion)).is_none() {
                        *error.borrow_mut() = Some("Cannot open the save dialog".to_owned());
                        ctx.request_repaint();
                        return None;
                    }
                    PickFuture { app: host, ctx: ctx.clone() }.await?
                };
                match save_name::choose(&dirs, &chosen, folder) {
                    Ok(path) => Some(path),
                    Err(reason) => {
                        *error.borrow_mut() = Some(format!("Cannot save: {reason}"));
                        ctx.request_repaint();
                        None
                    }
                }
            })
        }));
        let mut app = SolveApp::new(Session::default(), services);
        if let Some(prefs) = cc.storage.and_then(|s| solidcraft_ui_egui::prefs::stored(|k| s.get_string(k))) {
            app.load_prefs(&prefs);
        }
        // App-private recovery snapshots are independent of both the original and the export folder.
        if let Some(data) = files_app_data {
            let dir = data.join("recovery");
            solidcraft_ui_egui::recovery_ui::start(&mut app, &dir, Duration::MAX);
            solidcraft_ui_egui::prefs::set_autosave(&mut app);
            if let Some(saver) = app.autosave.as_mut() {
                saver.keep_current = true;
                solidcraft_engine::recovery::prune_open_designs(&dir);
            }
        }
        match &cc.wgpu_render_state {
            Some(rs) => install_viewport(&mut app, rs),
            None => solidcraft_ui_egui::gpu::install_cpu_picture_renderer(),
        }
        // The empty design takes Units of new designs, as in the other apps.
        solidcraft_ui_egui::prefs::apply_new_design(&mut app);
        Self {
            window,
            app,
            save_error,
            keyboard_field: None,
            dismissing: false,
            click_duration: None,
            frame_started: false,
            ctx: cc.egui_ctx.clone(),
            pointers: touch::PointerReader::default(),
        }
    }
}

impl Drop for Pocket {
    fn drop(&mut self) {
        solidcraft_ui_egui::save_job::tick(&mut self.app, true);
        let lost = solidcraft_ui_egui::recovery_ui::close(&mut self.app);
        if !lost.is_empty() {
            log::error!("Recovery could not retain {} design(s)", lost.len());
        }
    }
}

enum Picker<'a> {
    Open,
    Saved,
    Name(&'a str),
    Copy(solidcraft_ui_egui::DeviceCopy<'a>),
}

/// Launch the requested Java file flow. None if the call failed.
#[allow(unsafe_code)]
fn launch_picker(app: &AndroidApp, picker: Picker<'_>) -> Option<()> {
    // SAFETY: the VM and activity pointers come from the running NativeActivity and stay valid.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        // SAFETY: the activity reference is the live NativeActivity object.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        match picker {
            Picker::Name(name) => {
                let label = env.new_string(name)?;
                env.call_method(&activity, jni_str!("saveName"), jni_sig!("(Ljava/lang/String;)V"), &[jni::JValue::from(&label)])?;
            }
            Picker::Copy(copy) => {
                let (method, path) = match copy {
                    solidcraft_ui_egui::DeviceCopy::Written(path) => (jni_str!("fileWritten"), path),
                    solidcraft_ui_egui::DeviceCopy::SavedVersion(path) => (jni_str!("savedVersion"), path),
                };
                let file = env.new_string(path)?;
                env.call_method(&activity, method, jni_sig!("(Ljava/lang/String;)V"), &[jni::JValue::from(&file)])?;
            }
            Picker::Open | Picker::Saved => {
                let method = if matches!(picker, Picker::Saved) { jni_str!("savedFiles") } else { jni_str!("pickFile") };
                env.call_method(&activity, method, jni_sig!("()V"), &[])?;
            }
        }
        Ok(())
    })
    .ok()
}

/// Asks `PocketActivity.takeResult()`: None while the user is choosing; Some(None) when cancelled
/// (or when the call fails); Some(Some(path)) with the copied file.
#[allow(unsafe_code)]
fn take_picked(app: &AndroidApp) -> Option<Option<String>> {
    // SAFETY: as in `launch_picker`.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| -> jni::errors::Result<Option<Option<String>>> {
        // SAFETY: as in `launch_picker`.
        let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
        let value = env.call_method(&activity, jni_str!("takeResult"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        if value.is_null() {
            return Ok(None);
        }
        let text = env.cast_local::<JString>(value)?.try_to_string(env)?;
        Ok(Some((!text.is_empty()).then_some(text)))
    })
    .unwrap_or(Some(None))
}

/// The picker's answer. The activity cannot call back into Rust, so it is polled; while waiting,
/// the app asks again every 200 ms.
struct PickFuture {
    app: AndroidApp,
    ctx: egui::Context,
}

impl Future for PickFuture {
    type Output = Option<String>;

    fn poll(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Self::Output> {
        match take_picked(&self.app) {
            Some(answer) => Poll::Ready(answer),
            None => {
                self.ctx.request_repaint_after(Duration::from_millis(200));
                Poll::Pending
            }
        }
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
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        // Android draws dark system icons on the uncovered edges, including in dark designs.
        let fill = if visuals.dark_mode { egui::Visuals::light().panel_fill } else { visuals.panel_fill };
        fill.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(limit) = self.click_duration.take() {
            ctx.options_mut(|o| o.input_options.max_click_duration = limit);
        }
        self.app.logic(ctx);
        if let Some(error) = self.save_error.borrow_mut().take() {
            self.app.set_status(error, true);
        }
    }
    /// Every window event goes to the raw input stream first, source and all (a pen is not a
    /// finger); the answer is only about painting, so eframe keeps deciding that.
    fn repaint_on_window_event(&mut self, event: &winit::event::WindowEvent) -> Option<bool> {
        self.pointers.note(event, self.ctx.pixels_per_point());
        None
    }
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // NativeActivity can give Vulkan the entire surface even with decor fitting enabled.
        // Keep pointer coordinates in surface space. Only the layout bounds are inset.
        if let Some(screen) = raw.screen_rect {
            let bounds = self.window.content_rect();
            let scale = raw.viewport().native_pixels_per_point.map_or_else(|| ctx.pixels_per_point(), |dpi| dpi * ctx.zoom_factor());
            let insets = touch::safe_area(screen.size(), scale, [bounds.left, bounds.top, bounds.right, bounds.bottom]);
            if !self.frame_started || ctx.input(|i| i.safe_area_insets()) != insets {
                self.frame_started = true;
                log::info!("PocketCAD content bounds: {:?}", screen - insets);
            }
            raw.safe_area_insets = Some(insets);
        }
        touch::cancel_pointer(ctx, raw);
        touch::overlay_back(raw, &mut self.dismissing, || {
            self.app.home.open
                || self.app.ui.palette_open
                || solidcraft_ui_egui::ui_kit::Menu::any_open(ctx)
                || egui::Popup::is_any_open(ctx)
                || ctx.memory(|memory| memory.top_modal_layer().is_some())
        });
        self.app.raw_input_hook_with_input(ctx, raw, self.pointers.take());
        self.click_duration = touch::allow_delayed_tap(ctx, raw, self.pointers.release.take());
    }
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.app.ui(&mut touch::content_ui(ui));
        self.app.retain_view_pictures(frame.wgpu_render_state());
        // A field that takes focus by itself (a dimension while sketching, Extrude's distance, a
        // fillet radius) would raise the soft keyboard over half the screen and the next tap would
        // land on it; it shows only once the person taps the field. Typing on a hardware keyboard
        // still reaches the field: egui gets key events whether or not the IME is allowed.
        touch::gate_keyboard(ui.ctx(), &mut self.keyboard_field);
    }
    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(solidcraft_ui_egui::prefs::STORAGE_KEY, self.app.prefs());
    }
}
