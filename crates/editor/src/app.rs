//! The editor window.

use crate::params;
use crate::render::{Frame, Job, Loader, Renderer, ViewMode};
use crate::session::{self, Entry, Filter};
use crate::sidecar::{self, Rating, Sidecar};
use eframe::egui;
use hl_core::LinearImage;
use hl_film::{FilmStock, presets};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many pixels the preview is rendered at. Radii are fractions of the long
/// edge, so the look is the same at every quality; only the detail changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Quality {
    /// 1400 px long edge. Quick, but soft on a large or high-density screen.
    Fast,
    /// 2800 px long edge.
    Sharp,
    /// Every pixel of the file. Slowest, and the most memory.
    Full,
}

impl Quality {
    const ALL: [Quality; 3] = [Quality::Fast, Quality::Sharp, Quality::Full];

    fn label(self) -> &'static str {
        match self {
            Quality::Fast => "Fast (1400 px)",
            Quality::Sharp => "Sharp (2800 px)",
            Quality::Full => "Full resolution",
        }
    }

    /// Long edge in pixels; 0 means no downscale.
    fn edge(self) -> usize {
        match self {
            Quality::Fast => 1400,
            Quality::Sharp => 2800,
            Quality::Full => 0,
        }
    }
}

/// A scene loaded into the editor.
struct Scene {
    path: PathBuf,
    full: Arc<LinearImage>,
    preview: Arc<LinearImage>,
}

/// Editor state.
pub struct App {
    folder_text: String,
    /// Folder currently listed, and the folders inside it, for the browser.
    cwd: PathBuf,
    subdirs: Vec<PathBuf>,
    zoom: f32,
    pan: egui::Vec2,
    entries: Vec<Entry>,
    filter: Filter,
    selected: Option<usize>,

    scene: Option<Scene>,
    scene_ev: f32,
    stock: FilmStock,
    /// The stock Reset returns to: the preset picked, or the file loaded.
    base_stock: FilmStock,
    quality: Quality,
    view: ViewMode,
    dirty: bool,

    renderer: Renderer,
    loader: Loader,
    job_id: u64,
    shown_id: u64,
    texture: Option<egui::TextureHandle>,
    last_ms: u128,
    status: String,
    export_busy: Arc<std::sync::atomic::AtomicBool>,
    stock_path: String,

    screenshot: Option<PathBuf>,
    frames_since_ready: u32,
}

impl App {
    /// Build the app. `folder` is opened if given. `screenshot` saves the window
    /// to a file once the first preview is on screen, then quits.
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        folder: Option<PathBuf>,
        image: Option<PathBuf>,
        screenshot: Option<PathBuf>,
    ) -> Self {
        let (ctx_a, ctx_b) = (cc.egui_ctx.clone(), cc.egui_ctx.clone());
        let mut app = Self {
            folder_text: String::new(),
            cwd: PathBuf::new(),
            subdirs: vec![],
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            entries: vec![],
            filter: Filter::default(),
            selected: None,
            scene: None,
            scene_ev: 0.0,
            stock: presets::by_name("neutral").expect("built-in"),
            base_stock: presets::by_name("neutral").expect("built-in"),
            quality: Quality::Sharp,
            view: ViewMode::Print,
            dirty: false,
            renderer: Renderer::new(move || ctx_a.request_repaint()),
            loader: Loader::new(move || ctx_b.request_repaint()),
            job_id: 0,
            shown_id: 0,
            texture: None,
            last_ms: 0,
            status: "Open a folder of images to begin.".into(),
            export_busy: Arc::default(),
            stock_path: "my-stock.toml".into(),
            screenshot,
            frames_since_ready: 0,
        };
        if let Some(f) = folder.or_else(|| {
            image
                .as_ref()
                .and_then(|i| i.parent().map(Path::to_path_buf))
        }) {
            app.open_folder(&f);
            if let Some(img) = image
                && let Some(i) = app
                    .entries
                    .iter()
                    .position(|e| e.path.canonicalize().ok() == img.canonicalize().ok())
            {
                app.select(i);
            }
        } else {
            // Nothing given: start browsing from home (or the current folder).
            let start = std::env::var_os("HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default();
            app.folder_text = start.display().to_string();
            app.list_subdirs(&start);
        }
        app
    }

    /// List the folders inside `dir` for the browser. Hidden folders are skipped.
    fn list_subdirs(&mut self, dir: &Path) {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().starts_with('.'))
            })
            .collect();
        dirs.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
        self.subdirs = dirs;
        self.cwd = dir.to_path_buf();
    }

    fn open_folder(&mut self, dir: &Path) {
        self.list_subdirs(dir);
        match session::scan_folder(dir) {
            Ok(entries) => {
                self.status = format!("{} images in {}", entries.len(), dir.display());
                self.folder_text = dir.display().to_string();
                self.entries = entries;
                self.selected = None;
                let vis = session::visible(&self.entries, self.filter);
                if let Some(first) = vis.first() {
                    self.select(*first);
                }
            }
            Err(e) => self.status = format!("Cannot open {}: {e}", dir.display()),
        }
    }

    fn select(&mut self, index: usize) {
        self.save_sidecar();
        self.selected = Some(index);
        self.scene = None;
        self.zoom = 1.0;
        self.pan = egui::Vec2::ZERO;
        let path = self.entries[index].path.clone();
        // A saved look wins. With none, keep the current settings so a look carries across a set.
        if let Some(sc) = sidecar::load(&path) {
            self.base_stock = presets::by_name(&sc.stock.name).unwrap_or_else(|| sc.stock.clone());
            self.stock = sc.stock;
            self.scene_ev = sc.scene_ev;
        }
        self.status = format!("Loading {}…", path.display());
        self.loader.load(path);
    }

    fn save_sidecar(&mut self) {
        let Some(i) = self.selected else { return };
        let Some(e) = self.entries.get(i) else { return };
        let sc = Sidecar {
            rating: e.rating,
            scene_ev: self.scene_ev,
            stock: self.stock.clone(),
        };
        if let Err(err) = sidecar::save(&e.path, &sc) {
            self.status = format!("Could not save settings: {err}");
        }
    }

    fn rate(&mut self, rating: Rating) {
        if let Some(i) = self.selected {
            self.entries[i].rating = rating;
            self.save_sidecar();
        }
    }

    fn move_selection(&mut self, by: isize) {
        let vis = session::visible(&self.entries, self.filter);
        if let Some(next) = session::step(&vis, self.selected, by)
            && Some(next) != self.selected
        {
            self.select(next);
        }
    }

    /// Rebuild the preview from the full image after a quality change.
    fn rebuild_preview(&mut self) {
        let edge = self.quality.edge();
        if let Some(sc) = &mut self.scene {
            sc.preview = Arc::new(sc.full.downscaled(edge));
            self.dirty = true;
        }
    }

    fn submit_render(&mut self) {
        let Some(scene) = &self.scene else { return };
        let mut img = (*scene.preview).clone();
        img.scale(2f32.powf(self.scene_ev));
        self.job_id += 1;
        self.renderer.submit(Job {
            id: self.job_id,
            image: Arc::new(img),
            stock: self.stock.clone(),
            view: self.view,
        });
        self.dirty = false;
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(loaded) = self.loader.latest() {
            let current = self
                .selected
                .and_then(|i| self.entries.get(i))
                .map(|e| e.path.clone());
            if current.as_ref() == Some(&loaded.path) {
                match loaded.image {
                    Ok(full) => {
                        let preview = Arc::new(full.downscaled(self.quality.edge()));
                        // First time we see this image and it has no saved look: expose it sensibly.
                        if sidecar::load(&loaded.path).is_none() {
                            self.scene_ev = preview.auto_exposure_gain(0.18).log2();
                        }
                        self.status = format!(
                            "{} — {}x{}",
                            loaded.path.display(),
                            full.width(),
                            full.height()
                        );
                        self.scene = Some(Scene {
                            path: loaded.path,
                            full,
                            preview,
                        });
                        self.dirty = true;
                    }
                    Err(e) => self.status = format!("Cannot open {}: {e}", loaded.path.display()),
                }
            }
        }
        if let Some(frame) = self.renderer.latest() {
            self.show_frame(ctx, frame);
        }
    }

    fn show_frame(&mut self, ctx: &egui::Context, frame: Frame) {
        if frame.id < self.shown_id {
            return;
        }
        self.shown_id = frame.id;
        self.last_ms = frame.millis;
        if let Some(e) = &frame.error {
            self.status = format!("Stock problem: {e}");
        }
        let image = egui::ColorImage::from_rgb(frame.size, &frame.rgb8);
        match &mut self.texture {
            Some(t) => t.set(image, egui::TextureOptions::LINEAR),
            None => {
                self.texture =
                    Some(ctx.load_texture("preview", image, egui::TextureOptions::LINEAR))
            }
        }
        if self.screenshot.is_some() {
            self.frames_since_ready += 1;
        }
    }

    fn export(&mut self) {
        let Some(scene) = &self.scene else { return };
        if self
            .export_busy
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            return;
        }
        let out = scene.path.with_file_name(format!(
            "{}.print.png",
            scene.path.file_stem().unwrap_or_default().to_string_lossy()
        ));
        let (full, stock, ev, busy) = (
            scene.full.clone(),
            self.stock.clone(),
            self.scene_ev,
            self.export_busy.clone(),
        );
        self.status = format!("Exporting {}…", out.display());
        std::thread::spawn(move || {
            let result = (|| -> anyhow::Result<()> {
                let mut img = (*full).clone();
                img.scale(2f32.powf(ev));
                let film = hl_film::Film::new(stock)?;
                hl_core::io::save(&film.develop(&img), &out)?;
                Ok(())
            })();
            match result {
                Ok(()) => eprintln!("exported {}", out.display()),
                Err(e) => eprintln!("export failed: {e}"),
            }
            busy.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }

    fn files_panel(&mut self, ui: &mut egui::Ui) {
        // Button first in a right-to-left layout, so the text box takes exactly what
        // is left. Sizing the box from `available_width()` overflowed the panel by
        // the button's width, and the panel grew a little every frame.
        let mut open = false;
        let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
        // A fixed-height row: with_layout alone would take the panel's whole height.
        ui.allocate_ui_with_layout(
            row,
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                open |= ui.button("Open").clicked();
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.folder_text)
                        .desired_width(f32::INFINITY)
                        .hint_text("folder path"),
                );
                open |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            },
        );
        if open {
            let dir = PathBuf::from(self.folder_text.trim());
            self.open_folder(&dir);
        }
        let mut go = None;
        egui::CollapsingHeader::new("Folders")
            .default_open(true)
            .show(ui, |ui| {
                if let Some(parent) = self.cwd.parent()
                    && ui.selectable_label(false, "⬆  ..").clicked()
                {
                    go = Some(parent.to_path_buf());
                }
                egui::ScrollArea::vertical()
                    .id_salt("folders")
                    .max_height(160.0)
                    .show(ui, |ui| {
                        for d in &self.subdirs {
                            let name = d
                                .file_name()
                                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
                            if ui.selectable_label(false, format!("📁  {name}")).clicked() {
                                go = Some(d.clone());
                            }
                        }
                    });
            });
        if let Some(dir) = go {
            self.open_folder(&dir);
        }
        egui::ComboBox::from_id_salt("filter")
            .selected_text(self.filter.label())
            .show_ui(ui, |ui| {
                for f in Filter::ALL {
                    ui.selectable_value(&mut self.filter, f, f.label());
                }
            });
        let picks = self
            .entries
            .iter()
            .filter(|e| e.rating == Rating::Pick)
            .count();
        ui.small(format!("{} images, {picks} picked", self.entries.len()));
        ui.separator();
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for i in session::visible(&self.entries, self.filter) {
                    let e = &self.entries[i];
                    let mark = match e.rating {
                        Rating::Pick => "★ ",
                        Rating::Reject => "✗ ",
                        Rating::Unrated => "   ",
                    };
                    if ui
                        .selectable_label(self.selected == Some(i), format!("{mark}{}", e.name()))
                        .clicked()
                    {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            self.select(i);
        }
    }

    fn controls_panel(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;
        ui.horizontal(|ui| {
            for v in ViewMode::ALL {
                changed |= ui.selectable_value(&mut self.view, v, v.label()).changed();
            }
        });
        ui.horizontal(|ui| {
            let mut ev = f64::from(self.scene_ev);
            if ui
                .add(egui::Slider::new(&mut ev, -8.0..=8.0).text("scene exposure (EV)"))
                .changed()
            {
                self.scene_ev = ev as f32;
                changed = true;
            }
            if ui
                .button("Auto")
                .on_hover_text("Put the average brightness at mid-gray")
                .clicked()
                && let Some(s) = &self.scene
            {
                self.scene_ev = s.preview.auto_exposure_gain(0.18).log2();
                changed = true;
            }
        });
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Stock");
            egui::ComboBox::from_id_salt("stock")
                .selected_text(&self.stock.name)
                .show_ui(ui, |ui| {
                    for name in presets::NAMES {
                        if ui.selectable_label(self.stock.name == name, name).clicked() {
                            self.stock = presets::by_name(name).expect("listed");
                            self.base_stock = self.stock.clone();
                            changed = true;
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            let modified = self.stock != self.base_stock;
            if ui
                .add_enabled(modified, egui::Button::new("↺ Reset to stock"))
                .on_hover_text(
                    "Undo every tweak and go back to the stock as it was picked or loaded",
                )
                .clicked()
            {
                self.stock = self.base_stock.clone();
                changed = true;
            }
            if modified {
                ui.small("modified");
            }
        });
        ui.horizontal(|ui| {
            ui.label("Preview");
            let before = self.quality;
            egui::ComboBox::from_id_salt("quality")
                .selected_text(self.quality.label())
                .show_ui(ui, |ui| {
                    for q in Quality::ALL {
                        ui.selectable_value(&mut self.quality, q, q.label());
                    }
                });
            if self.quality != before {
                self.rebuild_preview();
            }
        });
        if let Some(sc) = &self.scene {
            let (p, f) = (&sc.preview, &sc.full);
            // 3 f32 channels; one copy is cloned per render, and film keeps a few more.
            let mb = (p.width() * p.height() * 12) as f32 / 1.0e6;
            ui.small(format!(
                "{}x{} rendered of {}x{} file (~{mb:.0} MB per buffer)",
                p.width(),
                p.height(),
                f.width(),
                f.height()
            ));
        }
        ui.small(&self.stock.description);
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.stock_path).desired_width(150.0));
            if ui.button("Save").clicked() {
                self.status = match std::fs::write(&self.stock_path, self.stock.to_toml()) {
                    Ok(()) => format!("Saved stock to {}", self.stock_path),
                    Err(e) => format!("Could not save: {e}"),
                };
            }
            if ui.button("Load").clicked() {
                match std::fs::read_to_string(&self.stock_path)
                    .map_err(|e| e.to_string())
                    .and_then(|t| FilmStock::from_toml(&t).map_err(|e| e.to_string()))
                {
                    Ok(s) => {
                        self.base_stock = s.clone();
                        self.stock = s;
                        changed = true;
                        self.status = format!("Loaded stock from {}", self.stock_path);
                    }
                    Err(e) => self.status = format!("Could not load: {e}"),
                }
            }
        });
        ui.separator();

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                changed |= params::stock_ui(ui, &mut self.stock);
            });
        if changed {
            self.dirty = true;
        }
    }

    /// Fit-to-window preview with zoom (ctrl+scroll or scroll, anchored at the
    /// cursor) and pan (middle or left drag). Double-click or `F` fits; `1` is 100%.
    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        let (rect, resp) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        let Some(tex) = self.texture.clone().filter(|_| self.scene.is_some()) else {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "No image",
                egui::FontId::proportional(16.0),
                ui.visuals().weak_text_color(),
            );
            return;
        };
        let size = tex.size_vec2();
        let fit = (rect.width() / size.x).min(rect.height() / size.y);

        if resp.hovered() {
            let (zoom_delta, scroll, key_fit, key_100) = ui.input(|i| {
                (
                    i.zoom_delta(),
                    i.smooth_scroll_delta.y,
                    i.key_pressed(egui::Key::F),
                    i.key_pressed(egui::Key::Num1),
                )
            });
            // Ctrl+scroll arrives as zoom_delta; plain scroll as scroll.
            let mut factor = zoom_delta * (scroll * 0.005).exp();
            if key_fit {
                self.zoom = 1.0;
                self.pan = egui::Vec2::ZERO;
                factor = 1.0;
            }
            if key_100 {
                // 1:1 means one screen pixel per pixel of the source file.
                let full_w = self
                    .scene
                    .as_ref()
                    .map_or(size.x, |sc| sc.full.width() as f32);
                let target = full_w / (ui.ctx().pixels_per_point() * size.x * fit);
                factor = target / self.zoom;
            }
            if factor != 1.0 {
                let new_zoom = (self.zoom * factor).clamp(0.1, 64.0);
                let f = new_zoom / self.zoom;
                if let Some(p) = resp.hover_pos() {
                    let c = rect.center() + self.pan;
                    self.pan = (p + (c - p) * f) - rect.center();
                }
                self.zoom = new_zoom;
            }
        }
        if resp.dragged_by(egui::PointerButton::Middle)
            || resp.dragged_by(egui::PointerButton::Primary)
        {
            self.pan += resp.drag_delta();
        }
        if resp.double_clicked() {
            self.zoom = 1.0;
            self.pan = egui::Vec2::ZERO;
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(if resp.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }

        let shown = size * fit * self.zoom;
        let img_rect = egui::Rect::from_center_size(rect.center() + self.pan, shown);
        ui.painter().with_clip_rect(rect).image(
            tex.id(),
            img_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        ui.painter().with_clip_rect(rect).text(
            rect.right_top() + egui::vec2(-8.0, 8.0),
            egui::Align2::RIGHT_TOP,
            format!(
                "{:.0}% of source pixels",
                self.scene.as_ref().map_or(0.0, |sc| {
                    shown.x * ui.ctx().pixels_per_point() / sc.full.width() as f32 * 100.0
                })
            ),
            egui::FontId::monospace(12.0),
            ui.visuals().weak_text_color(),
        );
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (next, prev, pick, reject, clear) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::P),
                i.key_pressed(egui::Key::X),
                i.key_pressed(egui::Key::U),
            )
        });
        if pick {
            self.rate(Rating::Pick);
        }
        if reject {
            self.rate(Rating::Reject);
        }
        if clear {
            self.rate(Rating::Unrated);
        }
        if next {
            self.move_selection(1);
        }
        if prev {
            self.move_selection(-1);
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else {
            return;
        };
        // Wait until a preview has been on screen for a few frames.
        if self.frames_since_ready >= 1 && self.scene.is_some() && !self.dirty {
            self.frames_since_ready += 1;
            if self.frames_since_ready == 6 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            ctx.request_repaint();
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let (w, h) = (img.width() as u32, img.height() as u32);
            let rgba: Vec<u8> = img.pixels.iter().flat_map(|p| p.to_array()).collect();
            match image::save_buffer(&path, &rgba, w, h, image::ColorType::Rgba8) {
                Ok(()) => eprintln!("wrote screenshot {}", path.display()),
                Err(e) => eprintln!("screenshot failed: {e}"),
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        self.keys(ctx);

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.last_ms > 0 {
                        ui.small(format!("preview {} ms", self.last_ms));
                    }
                    ui.small("←/→ move   P pick   X reject   U clear");
                });
            });
        });
        egui::SidePanel::left("files")
            .default_width(260.0)
            .width_range(200.0..=420.0)
            .show(ctx, |ui| self.files_panel(ui));
        egui::SidePanel::right("controls")
            .default_width(380.0)
            .width_range(300.0..=560.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .button("Export full size")
                        .on_hover_text("Writes <name>.print.png next to the image")
                        .clicked()
                    {
                        self.export();
                    }
                    if self.export_busy.load(std::sync::atomic::Ordering::SeqCst) {
                        ui.spinner();
                    }
                });
                self.controls_panel(ui);
            });
        egui::CentralPanel::default().show(ctx, |ui| self.preview_panel(ui));

        if self.dirty {
            self.submit_render();
        }
        self.handle_screenshot(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_sidecar();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hl_core::LinearImage;

    #[test]
    fn quality_levels_get_sharper_and_full_keeps_every_pixel() {
        assert!(Quality::Fast.edge() < Quality::Sharp.edge());
        let img = LinearImage::new(5184, 3888);
        assert_eq!(img.downscaled(Quality::Full.edge()).width(), 5184);
        // Integer box factor: a 5184 px file at "Sharp" keeps 2592 px, not 1296.
        assert_eq!(img.downscaled(Quality::Sharp.edge()).width(), 2592);
        assert_eq!(img.downscaled(Quality::Fast.edge()).width(), 1296);
    }
}
