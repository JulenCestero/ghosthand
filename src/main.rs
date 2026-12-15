#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod geom;
mod i18n;
mod kit;
mod sim;
mod snapshot;
mod theme;
mod view;

use eframe::egui::{self, Color32, Pos2, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use sim::{Config, Engine};
use std::str::FromStr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CFG_KEY: &str = "config";
const WINDOW_SIZE: [f32; 2] = [480.0, 880.0];
const CAPTURE_DELAY: Duration = Duration::from_millis(400);

#[derive(PartialEq, Clone, Copy)]
enum OverlayMode {
    Rect,
    Polygon,
}

struct Overlay {
    mode: OverlayMode,
    points: Vec<[i32; 2]>,
    shot: egui::TextureHandle,
    img_size: [f32; 2],
    origin: [i32; 2],
    focused: bool,
}

struct App {
    cfg: Config,
    shared_cfg: Arc<Mutex<Config>>,
    engine: Arc<Engine>,
    hotkeys: GlobalHotKeyManager,
    hotkey: Option<HotKey>,
    hotkey_id: Arc<AtomicU32>,
    hotkey_error: Option<String>,
    capturing_hotkey: bool,
    overlay: Option<Overlay>,
    pending_overlay: Option<(OverlayMode, Vec<[i32; 2]>, Instant)>,
    restore_rect: Option<egui::Rect>,
    open: Option<view::Section>,
    applied_theme: Option<theme::Theme>,
    snapshot: Option<snapshot::Snapshot>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let cfg: Config = cc
            .storage
            .and_then(|s| eframe::get_value(s, CFG_KEY))
            .unwrap_or_default();
        theme::install_fonts(&cc.egui_ctx);
        let shared_cfg = Arc::new(Mutex::new(cfg.clone()));
        let engine = Arc::new(Engine::new());
        let hotkey_id = Arc::new(AtomicU32::new(0));

        // The handler runs in the message loop of the window, so it works even when the window is minimized.
        {
            let (engine, shared_cfg, hotkey_id, ctx) = (
                engine.clone(),
                shared_cfg.clone(),
                hotkey_id.clone(),
                cc.egui_ctx.clone(),
            );
            GlobalHotKeyEvent::set_event_handler(Some(move |ev: GlobalHotKeyEvent| {
                if ev.state == HotKeyState::Pressed && ev.id == hotkey_id.load(Ordering::SeqCst) {
                    let cfg = shared_cfg.lock().unwrap().clone();
                    engine.toggle(cfg);
                    ctx.request_repaint();
                }
            }));
        }

        let mut app = Self {
            cfg,
            shared_cfg,
            engine,
            hotkeys: GlobalHotKeyManager::new().expect("could not start the hotkey manager"),
            hotkey: None,
            hotkey_id,
            hotkey_error: None,
            capturing_hotkey: false,
            overlay: None,
            pending_overlay: None,
            restore_rect: None,
            open: None,
            applied_theme: None,
            snapshot: snapshot::Snapshot::from_env(),
        };
        app.register_hotkey();
        if let Some(s) = &app.snapshot {
            app.open = s.open;
            if s.start {
                app.engine.start(app.cfg.clone());
            }
        }
        app
    }

    fn unregister_hotkey(&mut self) {
        if let Some(hk) = self.hotkey.take()
            && let Err(e) = self.hotkeys.unregister(hk)
        {
            self.hotkey_error = Some(match self.cfg.lang {
                i18n::Lang::En => format!("Could not release the previous hotkey: {e}"),
                i18n::Lang::Es => format!("No se pudo liberar la hotkey anterior: {e}"),
            });
        }
    }

    fn register_hotkey(&mut self) {
        self.hotkey_error = None;
        self.unregister_hotkey();
        match HotKey::from_str(&self.cfg.hotkey) {
            Ok(hk) => match self.hotkeys.register(hk) {
                Ok(()) => {
                    self.hotkey_id.store(hk.id(), Ordering::SeqCst);
                    self.hotkey = Some(hk);
                }
                Err(e) => {
                    self.hotkey_error = Some(match self.cfg.lang {
                        i18n::Lang::En => format!("Could not register {}: {e}", self.cfg.hotkey),
                        i18n::Lang::Es => format!("No se pudo registrar {}: {e}", self.cfg.hotkey),
                    })
                }
            },
            Err(e) => {
                self.hotkey_error = Some(match self.cfg.lang {
                    i18n::Lang::En => format!("Invalid hotkey {}: {e}", self.cfg.hotkey),
                    i18n::Lang::Es => format!("Hotkey inválida {}: {e}", self.cfg.hotkey),
                })
            }
        }
    }

    fn capture_hotkey(&mut self, ctx: &egui::Context) {
        let pressed = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, mods)) = pressed else { return };
        self.capturing_hotkey = false;
        if key != egui::Key::Escape
            && let Some(code) = key_code(key)
        {
            let mut s = String::new();
            if mods.ctrl {
                s.push_str("ctrl+");
            }
            if mods.alt {
                s.push_str("alt+");
            }
            if mods.shift {
                s.push_str("shift+");
            }
            s.push_str(&code);
            self.cfg.hotkey = s;
        }
        self.register_hotkey();
    }

    /// Moves the app off the screen so that it is not in the capture, which happens a few frames later.
    fn begin_overlay(&mut self, ctx: &egui::Context, mode: OverlayMode, points: Vec<[i32; 2]>) {
        // Off the screen instead of minimized, so egui keeps painting while the user defines the area.
        self.restore_rect = ctx.input(|i| i.viewport().outer_rect);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(Pos2::new(
            -30000.0, -30000.0,
        )));
        self.pending_overlay = Some((mode, points, Instant::now()));
    }

    fn finish_overlay(&mut self, ctx: &egui::Context) {
        if let Some(r) = self.restore_rect.take() {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(r.min));
        }
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    /// With the app off the screen, captures the monitor and turns the window into the overlay.
    fn poll_pending_overlay(&mut self, ctx: &egui::Context) {
        let Some((_, _, since)) = &self.pending_overlay else {
            return;
        };
        if since.elapsed() < CAPTURE_DELAY {
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        let (mode, points, _) = self.pending_overlay.take().unwrap();
        match capture_primary(ctx) {
            Ok((shot, img_size, origin)) => {
                self.overlay = Some(Overlay {
                    mode,
                    points,
                    shot,
                    img_size,
                    origin,
                    focused: false,
                });
            }
            Err(e) => {
                *self.engine.status.lock().unwrap() = sim::Status::CaptureFailed(e.to_string());
                self.finish_overlay(ctx);
            }
        }
        ctx.request_repaint();
    }

    fn overlay_ui(&mut self, ctx: &egui::Context) {
        let Some(mut ov) = self.overlay.take() else {
            return;
        };
        let ppp = ctx.pixels_per_point();
        let id = egui::ViewportId::from_hash_of("overlay");
        let builder = ViewportBuilder::default()
            .with_title(self.cfg.lang.pick("Define area", "Definir área"))
            .with_decorations(false)
            .with_position(Pos2::new(
                ov.origin[0] as f32 / ppp,
                ov.origin[1] as f32 / ppp,
            ))
            .with_inner_size(Vec2::new(ov.img_size[0] / ppp, ov.img_size[1] / ppp))
            .with_always_on_top()
            .with_taskbar(false);
        let lang = self.cfg.lang;
        let done =
            ctx.show_viewport_immediate(id, builder, |ui, _| Self::draw_overlay(ui, &mut ov, lang));
        if !ov.focused {
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
            ov.focused = true;
        }
        match done {
            None => {
                self.overlay = Some(ov);
                ctx.request_repaint();
                return;
            }
            Some(false) => {}
            Some(true) => {
                self.cfg.screen = ov.img_size;
                if ov.mode == OverlayMode::Rect && ov.points.len() == 2 {
                    self.cfg.polygon = geom::rect_from_corners(ov.points[0], ov.points[1]);
                } else if ov.points.len() >= 3 {
                    self.cfg.polygon = ov.points;
                }
            }
        }
        self.finish_overlay(ctx);
    }

    /// Returns Some(true) on accept and Some(false) on cancel.
    fn draw_overlay(ui: &mut egui::Ui, ov: &mut Overlay, l: i18n::Lang) -> Option<bool> {
        let ctx = ui.ctx().clone();
        let mut done: Option<bool> = None;
        let rect = ui.max_rect();
        let (img, origin) = (ov.img_size, ov.origin);
        // The capture fills the whole window: window position -> physical pixel, independent of DPI.
        let to_phys = |p: Pos2| {
            let x = (p.x - rect.min.x) / rect.width() * img[0];
            let y = (p.y - rect.min.y) / rect.height() * img[1];
            [origin[0] + x.round() as i32, origin[1] + y.round() as i32]
        };
        let to_local = |p: [i32; 2]| {
            Pos2::new(
                rect.min.x + (p[0] - origin[0]) as f32 / img[0] * rect.width(),
                rect.min.y + (p[1] - origin[1]) as f32 / img[1] * rect.height(),
            )
        };

        let resp = ui.allocate_rect(rect, Sense::click());
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
        {
            ov.points.push(to_phys(p));
        }
        if resp.secondary_clicked() {
            ov.points.pop();
        }
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) || i.viewport().close_requested() {
                done = Some(false);
            }
            if i.key_pressed(egui::Key::Enter) {
                done = Some(true);
            }
            if i.key_pressed(egui::Key::Backspace) {
                ov.points.pop();
            }
        });
        if ov.mode == OverlayMode::Rect && ov.points.len() == 2 {
            done = Some(true);
        }

        let painter = ui.painter();
        let uv = egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(ov.shot.id(), rect, uv, Color32::WHITE);
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(90));
        let hover = resp.hover_pos();
        let mut shape: Vec<Pos2> = ov.points.iter().map(|p| to_local(*p)).collect();
        if ov.mode == OverlayMode::Rect && shape.len() == 1 {
            if let Some(h) = hover {
                let a = shape[0];
                shape = vec![a, Pos2::new(h.x, a.y), h, Pos2::new(a.x, h.y)];
            }
        } else if let Some(h) = hover {
            shape.push(h);
        }
        let green = Color32::from_rgb(60, 220, 120);
        if shape.len() >= 2 {
            painter.add(egui::Shape::closed_line(shape, Stroke::new(2.0, green)));
        }
        for p in &ov.points {
            painter.circle_filled(to_local(*p), 5.0, green);
        }
        let help = match ov.mode {
            OverlayMode::Rect => l.pick(
                "Click two opposite corners · Right click: undo · Esc: cancel",
                "Clic en dos esquinas opuestas · Clic derecho: deshacer · Esc: cancelar",
            ),
            OverlayMode::Polygon => l.pick(
                "Click: add a vertex · Right click / Backspace: undo · Enter: accept · Esc: cancel",
                "Clic: añadir vértice · Clic derecho / Retroceso: deshacer · Enter: aceptar · Esc: cancelar",
            ),
        };
        let text = format!("{help}\n{} {}", ov.points.len(), l.pick("points", "puntos"));
        let galley = painter.layout(
            text,
            egui::FontId::proportional(20.0),
            Color32::WHITE,
            rect.width() - 40.0,
        );
        let pos = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.top() + 30.0);
        painter.rect_filled(
            egui::Rect::from_min_size(pos, galley.size()).expand(10.0),
            6.0,
            Color32::from_black_alpha(200),
        );
        painter.galley(pos, galley, Color32::WHITE);
        done
    }
}

/// The area can only be on the primary monitor: enigo moves the mouse in the coordinates of that monitor.
fn capture_primary(
    ctx: &egui::Context,
) -> Result<(egui::TextureHandle, [f32; 2], [i32; 2]), String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let m = monitors
        .into_iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .ok_or("no primary monitor")?;
    let origin = [
        m.x().map_err(|e| e.to_string())?,
        m.y().map_err(|e| e.to_string())?,
    ];
    let img = m.capture_image().map_err(|e| e.to_string())?;
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let tex = ctx.load_texture("capture", color, egui::TextureOptions::LINEAR);
    Ok((tex, [size[0] as f32, size[1] as f32], origin))
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.capturing_hotkey {
            self.capture_hotkey(ctx);
        }
        self.poll_pending_overlay(ctx);
        if let Some(s) = &mut self.snapshot {
            s.tick(ctx);
        }
        // Capturing a new hotkey leaves the current one unregistered, so it is not allowed while the simulation runs.
        if self.capturing_hotkey && self.engine.is_running() {
            self.capturing_hotkey = false;
            self.register_hotkey();
        }
        if self.applied_theme != Some(self.cfg.theme) {
            theme::apply(ctx, self.cfg.theme);
            self.applied_theme = Some(self.cfg.theme);
        }
        *self.shared_cfg.lock().unwrap() = self.cfg.clone();
        if self.engine.is_running() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.overlay_ui(&ctx);
        let bg = theme::palette(self.cfg.theme).bg;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(bg)
                    .inner_margin(egui::Margin::symmetric(20, 16)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
            });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, CFG_KEY, &self.cfg);
    }
}

fn key_code(key: egui::Key) -> Option<String> {
    let name = key.name();
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => {
            Some(format!("Key{}", c.to_ascii_uppercase()))
        }
        (Some(c), None) if c.is_ascii_digit() => Some(format!("Digit{c}")),
        (Some('F'), Some(d)) if d.is_ascii_digit() => Some(name.to_string()),
        _ => None,
    }
}

const APP_ID: &str = "ghosthand";

/// Copies the settings saved under the old app name (simulador-actividad), once.
fn migrate_old_config() {
    let (Some(new), Some(old)) = (
        eframe::storage_dir(APP_ID),
        eframe::storage_dir("simulador-actividad"),
    ) else {
        return;
    };
    let (new, old) = (new.join("app.ron"), old.join("app.ron"));
    if new.exists() || !old.exists() {
        return;
    }
    // Copy to a temporary file first, so a failed copy never leaves a half-written app.ron.
    let tmp = new.with_extension("ron.tmp");
    let copied = std::fs::create_dir_all(new.parent().unwrap_or(&new))
        .and_then(|()| std::fs::copy(&old, &tmp))
        .and_then(|_| std::fs::rename(&tmp, &new));
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&tmp);
        eprintln!("could not copy the old settings: {e}");
    }
}

fn main() -> eframe::Result {
    if std::env::var_os("GHOSTHAND_CONFIG_FILE").is_none() {
        migrate_old_config();
    }
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Ghosthand")
            .with_inner_size(WINDOW_SIZE)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .expect("valid PNG icon"),
            ),
        // Another configuration file, for tests that must not touch the user's file.
        persistence_path: std::env::var_os("GHOSTHAND_CONFIG_FILE").map(Into::into),
        ..Default::default()
    };
    eframe::run_native(APP_ID, options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}
