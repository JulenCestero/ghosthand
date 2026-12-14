#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod geom;
mod sim;

use eframe::egui::{self, Color32, Pos2, Sense, Stroke, Vec2, ViewportBuilder, ViewportCommand};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use sim::{Config, Engine, KbMode, LimitMode};
use std::str::FromStr;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CFG_KEY: &str = "config";
const WINDOW_SIZE: [f32; 2] = [480.0, 760.0];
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
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let cfg: Config = cc
            .storage
            .and_then(|s| eframe::get_value(s, CFG_KEY))
            .unwrap_or_default();
        let shared_cfg = Arc::new(Mutex::new(cfg.clone()));
        let engine = Arc::new(Engine::new());
        let hotkey_id = Arc::new(AtomicU32::new(0));

        // El handler corre en el bucle de mensajes de la ventana: funciona aunque esté minimizada.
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
            hotkeys: GlobalHotKeyManager::new().expect("no se pudo iniciar el gestor de hotkeys"),
            hotkey: None,
            hotkey_id,
            hotkey_error: None,
            capturing_hotkey: false,
            overlay: None,
            pending_overlay: None,
            restore_rect: None,
        };
        app.register_hotkey();
        app
    }

    fn unregister_hotkey(&mut self) {
        if let Some(hk) = self.hotkey.take()
            && let Err(e) = self.hotkeys.unregister(hk)
        {
            self.hotkey_error = Some(format!("No se pudo liberar la hotkey anterior: {e}"));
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
                    self.hotkey_error =
                        Some(format!("No se pudo registrar {}: {e}", self.cfg.hotkey))
                }
            },
            Err(e) => self.hotkey_error = Some(format!("Hotkey inválida {}: {e}", self.cfg.hotkey)),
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

    fn controls(&mut self, ui: &mut egui::Ui) {
        let running = self.engine.is_running();
        ui.horizontal(|ui| {
            let (label, color) = if running {
                ("Stop", Color32::from_rgb(190, 50, 50))
            } else {
                ("Start", Color32::from_rgb(40, 140, 70))
            };
            let btn =
                egui::Button::new(egui::RichText::new(label).size(20.0).color(Color32::WHITE))
                    .fill(color)
                    .min_size(Vec2::new(140.0, 40.0));
            if ui.add(btn).clicked() {
                self.engine.toggle(self.cfg.clone());
            }
            ui.vertical(|ui| {
                ui.label(format!("Hotkey: {}", self.cfg.hotkey));
                ui.label(self.engine.status.lock().unwrap().clone());
                if running && let Some(end) = *self.engine.ends_at.lock().unwrap() {
                    let left = (end - chrono::Local::now()).num_seconds().max(0);
                    ui.label(format!(
                        "Termina a las {} (quedan {}:{:02}:{:02})",
                        end.format("%H:%M"),
                        left / 3600,
                        left / 60 % 60,
                        left % 60
                    ));
                }
            });
        });
        if let Some(e) = &self.hotkey_error {
            ui.colored_label(Color32::LIGHT_RED, e);
        }
        ui.separator();

        ui.add_enabled_ui(!running, |ui| self.settings(ui));
        if running {
            ui.small("Para cambiar la configuración, para la simulación.");
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        ui.heading("Área");
        ui.label(match self.cfg.polygon.len() {
            0 => "Sin área definida".to_string(),
            n => format!("{n} vértices: {}", fmt_points(&self.cfg.polygon)),
        });
        ui.horizontal_wrapped(|ui| {
            if ui.button("Rectángulo (2 clics)").clicked() {
                self.begin_overlay(ui.ctx(), OverlayMode::Rect, Vec::new());
            }
            if ui.button("Polígono nuevo").clicked() {
                self.begin_overlay(ui.ctx(), OverlayMode::Polygon, Vec::new());
            }
            if ui
                .add_enabled(
                    !self.cfg.polygon.is_empty(),
                    egui::Button::new("Añadir puntos"),
                )
                .clicked()
            {
                self.begin_overlay(ui.ctx(), OverlayMode::Polygon, self.cfg.polygon.clone());
            }
            if ui.button("Borrar").clicked() {
                self.cfg.polygon.clear();
            }
        });

        ui.separator();
        ui.heading("Clics");
        interval_row(
            ui,
            "Cada",
            &mut self.cfg.click_interval,
            &mut self.cfg.click_delta,
            0.1,
        );

        ui.separator();
        ui.heading("Teclado");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.cfg.kb_mode, KbMode::None, "Nada");
            ui.radio_value(&mut self.cfg.kb_mode, KbMode::Keys, "Teclas sueltas");
            ui.radio_value(&mut self.cfg.kb_mode, KbMode::Text, "Texto");
        });
        match self.cfg.kb_mode {
            KbMode::None => {}
            KbMode::Keys => {
                ui.horizontal(|ui| {
                    ui.label("Teclas posibles");
                    ui.text_edit_singleline(&mut self.cfg.keys);
                });
                interval_row(
                    ui,
                    "Una cada",
                    &mut self.cfg.key_interval,
                    &mut self.cfg.key_delta,
                    0.1,
                );
            }
            KbMode::Text => {
                ui.label("Texto (una línea cada vez; al acabar vuelve a empezar):");
                egui::ScrollArea::vertical()
                    .max_height(160.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.cfg.text)
                                .desired_rows(7)
                                .desired_width(f32::INFINITY),
                        );
                    });
                interval_row(
                    ui,
                    "Una línea cada",
                    &mut self.cfg.line_interval,
                    &mut self.cfg.line_delta,
                    0.2,
                );
                ui.horizontal(|ui| {
                    ui.label("Velocidad");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.wpm)
                            .range(5.0..=200.0)
                            .suffix(" ppm"),
                    );
                    ui.checkbox(&mut self.cfg.enter_after_line, "Enter al final");
                    ui.checkbox(&mut self.cfg.typos, "Erratas corregidas");
                });
            }
        }

        ui.separator();
        ui.heading("Hotkey start/stop");
        ui.horizontal(|ui| {
            if self.capturing_hotkey {
                ui.label("Pulsa la nueva combinación (Esc cancela)…");
            } else {
                ui.label(&self.cfg.hotkey);
                if ui.button("Cambiar").clicked() {
                    self.capturing_hotkey = true;
                    self.unregister_hotkey();
                }
            }
        });

        ui.separator();
        ui.heading("Duración");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.cfg.limit_mode, LimitMode::None, "Sin límite");
            ui.radio_value(&mut self.cfg.limit_mode, LimitMode::Duration, "Durante");
            ui.radio_value(&mut self.cfg.limit_mode, LimitMode::Until, "Hasta las");
        });
        match self.cfg.limit_mode {
            LimitMode::None => {}
            LimitMode::Duration => {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.limit_hours)
                            .range(0..=72)
                            .suffix(" h"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.limit_minutes)
                            .range(0..=59)
                            .suffix(" min"),
                    );
                });
            }
            LimitMode::Until => {
                ui.horizontal(|ui| {
                    let two_digits = |n: f64, _| format!("{n:02}");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.until_hour)
                            .range(0..=23)
                            .custom_formatter(two_digits),
                    );
                    ui.label(":");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.until_minute)
                            .range(0..=59)
                            .custom_formatter(two_digits),
                    );
                    ui.small("(si ya ha pasado hoy, es mañana)");
                });
            }
        }
    }

    /// Saca la app de la pantalla para que no salga en la captura; esta se hace unos frames después.
    fn begin_overlay(&mut self, ctx: &egui::Context, mode: OverlayMode, points: Vec<[i32; 2]>) {
        // Fuera de la pantalla en vez de minimizada: así egui sigue pintando mientras se define el área.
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

    /// Con la app ya fuera de la pantalla, captura el monitor y convierte la ventana en el overlay.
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
                *self.engine.status.lock().unwrap() =
                    format!("No se pudo capturar la pantalla: {e}");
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
            .with_title("Definir área")
            .with_decorations(false)
            .with_position(Pos2::new(
                ov.origin[0] as f32 / ppp,
                ov.origin[1] as f32 / ppp,
            ))
            .with_inner_size(Vec2::new(ov.img_size[0] / ppp, ov.img_size[1] / ppp))
            .with_always_on_top()
            .with_taskbar(false);
        let done =
            ctx.show_viewport_immediate(id, builder, |ui, _| Self::draw_overlay(ui, &mut ov));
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
                if ov.mode == OverlayMode::Rect && ov.points.len() == 2 {
                    self.cfg.polygon = geom::rect_from_corners(ov.points[0], ov.points[1]);
                } else if ov.points.len() >= 3 {
                    self.cfg.polygon = ov.points;
                }
            }
        }
        self.finish_overlay(ctx);
    }

    /// Devuelve Some(true) al aceptar, Some(false) al cancelar.
    fn draw_overlay(ui: &mut egui::Ui, ov: &mut Overlay) -> Option<bool> {
        let ctx = ui.ctx().clone();
        let mut done: Option<bool> = None;
        let rect = ui.max_rect();
        let (img, origin) = (ov.img_size, ov.origin);
        // La captura ocupa toda la ventana: posición en ventana -> píxel físico, sin depender del DPI.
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
            OverlayMode::Rect => {
                "Clic en dos esquinas opuestas · Clic derecho: deshacer · Esc: cancelar"
            }
            OverlayMode::Polygon => {
                "Clic: añadir vértice · Clic derecho / Retroceso: deshacer · Enter: aceptar · Esc: cancelar"
            }
        };
        let text = format!("{help}\n{} puntos", ov.points.len());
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

/// Área definible solo en el monitor principal: enigo mueve el ratón en coordenadas de ese monitor.
fn capture_primary(
    ctx: &egui::Context,
) -> Result<(egui::TextureHandle, [f32; 2], [i32; 2]), String> {
    let monitors = xcap::Monitor::all().map_err(|e| e.to_string())?;
    let m = monitors
        .into_iter()
        .find(|m| m.is_primary().unwrap_or(false))
        .ok_or("no hay monitor principal")?;
    let origin = [
        m.x().map_err(|e| e.to_string())?,
        m.y().map_err(|e| e.to_string())?,
    ];
    let img = m.capture_image().map_err(|e| e.to_string())?;
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    let tex = ctx.load_texture("captura", color, egui::TextureOptions::LINEAR);
    Ok((tex, [size[0] as f32, size[1] as f32], origin))
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.capturing_hotkey {
            self.capture_hotkey(ctx);
        }
        self.poll_pending_overlay(ctx);
        *self.shared_cfg.lock().unwrap() = self.cfg.clone();
        if self.engine.is_running() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.overlay_ui(&ctx);
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
        });
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, CFG_KEY, &self.cfg);
    }
}

/// Fila "etiqueta [intervalo] ± [delta]" en segundos.
fn interval_row(ui: &mut egui::Ui, label: &str, base: &mut f64, delta: &mut f64, speed: f64) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(
            egui::DragValue::new(base)
                .range(0.2..=3600.0)
                .speed(speed)
                .suffix(" s"),
        );
        ui.label("±");
        ui.add(
            egui::DragValue::new(delta)
                .range(0.0..=3600.0)
                .speed(speed)
                .suffix(" s"),
        );
    });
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

fn fmt_points(points: &[[i32; 2]]) -> String {
    let s: Vec<String> = points
        .iter()
        .take(6)
        .map(|p| format!("({}, {})", p[0], p[1]))
        .collect();
    let more = if points.len() > 6 { " …" } else { "" };
    format!("{}{more}", s.join(" "))
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Simulador de actividad")
            .with_inner_size(WINDOW_SIZE)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .expect("icono PNG válido"),
            ),
        // Fichero de configuración alternativo, para pruebas sin tocar el del usuario.
        persistence_path: std::env::var_os("SIMULADOR_CONFIG_FILE").map(Into::into),
        ..Default::default()
    };
    eframe::run_native(
        "simulador-actividad",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
