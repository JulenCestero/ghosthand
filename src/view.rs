//! Ventana principal (diseño B): tarjeta de estado con anillo y ajustes en acordeón.

use chrono::Local;
use eframe::egui::{
    self, Align, Align2, FontId, Layout, Margin, RichText, Sense, Stroke, StrokeKind, pos2, vec2,
};
use std::f32::consts::TAU;
use std::time::Duration;

use crate::kit::{self, Fill};
use crate::sim::{self, Config, KbMode, LimitMode};
use crate::theme::{self, Palette, Theme};
use crate::{App, OverlayMode};

#[derive(Clone, Copy, PartialEq)]
pub enum Section {
    Area,
    Clicks,
    Keyboard,
    Limit,
    Hotkey,
}

const ROW_HEIGHT: f32 = 44.0;
const RING: f32 = 104.0;

fn secs(n: f64) -> String {
    format!("{n:.1} s").replace('.', ",")
}

fn hms(total: i64) -> String {
    let t = total.max(0);
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}

fn pretty_hotkey(h: &str) -> String {
    h.split('+')
        .map(|t| match t.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => "Mayús".to_string(),
            _ => t
                .trim_start_matches("Key")
                .trim_start_matches("Digit")
                .to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

fn area_summary(poly: &[[i32; 2]]) -> String {
    let xs: std::collections::BTreeSet<i32> = poly.iter().map(|p| p[0]).collect();
    let ys: std::collections::BTreeSet<i32> = poly.iter().map(|p| p[1]).collect();
    match poly.len() {
        0 => "sin definir".into(),
        4 if xs.len() == 2 && ys.len() == 2 => {
            let w = xs.iter().next_back().unwrap() - xs.iter().next().unwrap();
            let h = ys.iter().next_back().unwrap() - ys.iter().next().unwrap();
            format!("rectángulo · {w} × {h} px")
        }
        n => format!("polígono · {n} vértices"),
    }
}

fn limit_summary(cfg: &Config) -> String {
    match cfg.limit_mode {
        LimitMode::None => "sin límite".into(),
        LimitMode::Duration => match (cfg.limit_hours, cfg.limit_minutes) {
            (0, m) => format!("durante {m} min"),
            (h, 0) => format!("durante {h} h"),
            (h, m) => format!("durante {h} h {m} min"),
        },
        LimitMode::Until => format!("hasta las {:02}:{:02}", cfg.until_hour, cfg.until_minute),
    }
}

fn keyboard_summary(cfg: &Config) -> String {
    match cfg.kb_mode {
        KbMode::None => "nada".into(),
        KbMode::Keys => format!("teclas sueltas · cada {}", secs(cfg.key_interval)),
        KbMode::Text => {
            let n = cfg.text.lines().filter(|l| !l.trim().is_empty()).count();
            format!("texto · {n} líneas · {:.0} ppm", cfg.wpm)
        }
    }
}

fn mute(text: impl Into<String>, p: &Palette) -> RichText {
    RichText::new(text).color(p.mute)
}

fn secs_field(ui: &mut egui::Ui, v: &mut f64, min: f64) {
    ui.add(
        egui::DragValue::new(v)
            .range(min..=3600.0)
            .speed(0.1)
            .custom_formatter(|n, _| secs(n))
            .custom_parser(|s| {
                s.trim()
                    .trim_end_matches('s')
                    .trim()
                    .replace(',', ".")
                    .parse()
                    .ok()
            }),
    );
}

fn interval_row(ui: &mut egui::Ui, p: &Palette, label: &str, base: &mut f64, delta: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(mute(label, p));
        secs_field(ui, base, 0.2);
        ui.label(mute("±", p));
        secs_field(ui, delta, 0.0);
        let lo = (*base - *delta).max(0.2);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(mute(format!("entre {} y {}", secs(lo), secs(*base + *delta)), p).small());
        });
    });
}

impl App {
    pub(crate) fn controls(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(self.cfg.theme);
        let running = self.engine.is_running();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Simulador de actividad")
                    .family(theme::semibold())
                    .size(15.0),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.allocate_ui(vec2(160.0, 30.0), |ui| {
                    kit::segmented(
                        ui,
                        &mut self.cfg.theme,
                        &[(Theme::Dark, "Oscuro"), (Theme::Light, "Claro")],
                        &p,
                        30.0,
                    );
                });
            });
        });
        ui.add_space(4.0);
        self.hero(ui, &p, running);
        ui.add_space(2.0);
        let hint = if let Some(e) = &self.hotkey_error {
            RichText::new(e).color(theme::RED)
        } else if running {
            mute(
                format!(
                    "Ajustes bloqueados mientras corre. Pulsa Stop o {} para cambiarlos.",
                    pretty_hotkey(&self.cfg.hotkey)
                ),
                &p,
            )
        } else {
            mute("Toca una fila para cambiarla.", &p)
        };
        ui.label(hint.small());
        ui.add_space(2.0);
        egui::Frame::new()
            .fill(p.card)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(14)
            .inner_margin(Margin::symmetric(16, 2))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if running {
                    ui.multiply_opacity(0.7);
                }
                self.sections(ui, &p, running);
            });
    }

    fn hero(&mut self, ui: &mut egui::Ui, p: &Palette, running: bool) {
        let bg = ui.painter().add(egui::Shape::Noop);
        let resp = egui::Frame::new()
            .inner_margin(Margin::same(20))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(RING, RING), Sense::hover());
                    self.paint_ring(ui, rect, p, running);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.add_space(14.0);
                        let status = self.engine.status.lock().unwrap().clone();
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                            let pulse = if running {
                                0.55 + 0.45 * (ui.input(|i| i.time) as f32 * 3.0).sin().abs()
                            } else {
                                1.0
                            };
                            let c = if running { theme::TEAL } else { p.mute };
                            ui.painter()
                                .circle_filled(dot.center(), 4.5, c.gamma_multiply(pulse));
                            let title = if running { "En marcha" } else { "Detenido" };
                            ui.label(RichText::new(title).family(theme::semibold()).size(18.0));
                        });
                        let window = *self.engine.window.lock().unwrap();
                        let (l1, l2) = if running {
                            let end = window
                                .and_then(|w| w.ends)
                                .map(|e| format!("Termina a las {}", e.format("%H:%M")))
                                .unwrap_or_else(|| "Sin límite de tiempo".into());
                            let last = if status == "En marcha" {
                                "Preparando el primer clic…".to_string()
                            } else {
                                status
                            };
                            (end, last)
                        } else {
                            let first = if status == "Detenido" {
                                "Listo para empezar".to_string()
                            } else {
                                status
                            };
                            let kind = match self.cfg.polygon.len() {
                                0 => "Sin área",
                                _ if area_summary(&self.cfg.polygon).starts_with("rect") => {
                                    "Rectángulo"
                                }
                                _ => "Polígono",
                            };
                            (first, format!("{kind} · {}", limit_summary(&self.cfg)))
                        };
                        ui.label(mute(l1, p));
                        ui.label(mute(l2, p));
                    });
                });
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let chip_w = 64.0;
                    let w = ui.available_width() - chip_w - ui.spacing().item_spacing.x;
                    let (label, fill) = if running {
                        ("Stop", Fill::Solid(theme::RED))
                    } else {
                        ("Start", Fill::Gradient(theme::START_A, theme::START_B))
                    };
                    if kit::big_button(ui, vec2(w, 46.0), label, fill).clicked() {
                        self.engine.toggle(self.cfg.clone());
                    }
                    kit::chip(
                        ui,
                        &pretty_hotkey(&self.cfg.hotkey),
                        vec2(chip_w, 46.0),
                        p.hero_line,
                        p.text,
                    );
                });
            });
        let rect = resp.response.rect;
        ui.painter()
            .set(bg, kit::gradient_rect(rect, 18.0, p.hero_a, p.hero_b));
        ui.painter()
            .rect_stroke(rect, 18, Stroke::new(1.0, p.hero_line), StrokeKind::Inside);
        if running {
            ui.ctx().request_repaint_after(Duration::from_millis(50));
        }
    }

    fn paint_ring(&self, ui: &egui::Ui, rect: egui::Rect, p: &Palette, running: bool) {
        let painter = ui.painter();
        let c = rect.center();
        let now = Local::now();
        let (frac, start, big, small) = match (*self.engine.window.lock().unwrap(), running) {
            (Some(w), true) => match w.ends {
                Some(end) => {
                    let total = (end - w.started).num_milliseconds().max(1) as f32;
                    let left = (end - now).num_milliseconds().max(0) as f32;
                    (left / total, 0.0, hms((end - now).num_seconds()), "quedan")
                }
                None => (
                    0.25,
                    ui.input(|i| i.time) as f32 * 1.6 % TAU,
                    hms((now - w.started).num_seconds()),
                    "en marcha",
                ),
            },
            _ => match sim::limit_duration(&self.cfg, &now) {
                None => (0.0, 0.0, "∞".to_string(), "sin límite"),
                Some(d) => (0.0, 0.0, hms(d.as_secs() as i64), "durará"),
            },
        };
        painter.circle_filled(c, RING / 2.0 - 9.0, p.ring_in);
        kit::ring(painter, c, RING / 2.0 - 4.5, 9.0, frac, start, p.track);
        painter.text(
            c - vec2(0.0, 7.0),
            Align2::CENTER_CENTER,
            big,
            FontId::new(19.0, theme::semibold()),
            p.text,
        );
        painter.text(
            c + vec2(0.0, 14.0),
            Align2::CENTER_CENTER,
            small,
            FontId::proportional(11.0),
            p.mute,
        );
    }

    /// Fila del acordeón. Devuelve true si se ha pulsado.
    fn row(
        ui: &mut egui::Ui,
        p: &Palette,
        label: &str,
        summary: &str,
        open: bool,
        locked: bool,
        first: bool,
    ) -> bool {
        let sense = if locked {
            Sense::hover()
        } else {
            Sense::click()
        };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), sense);
        let painter = ui.painter();
        if !first {
            painter.hline(rect.x_range(), rect.top(), Stroke::new(1.0, p.line));
        }
        let y = rect.center().y;
        painter.text(
            pos2(rect.left(), y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.0),
            p.mute,
        );
        let mut right = rect.right();
        if !locked {
            let chev = if open { "−" } else { "+" };
            painter.text(
                pos2(right, y),
                Align2::RIGHT_CENTER,
                chev,
                FontId::proportional(15.0),
                p.mute,
            );
            right -= 20.0;
        }
        let color = if resp.hovered() {
            theme::INDIGO
        } else {
            p.text
        };
        painter.text(
            pos2(right, y),
            Align2::RIGHT_CENTER,
            summary,
            FontId::new(13.0, theme::semibold()),
            color,
        );
        if !locked {
            resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        resp.clicked()
    }

    fn sections(&mut self, ui: &mut egui::Ui, p: &Palette, locked: bool) {
        let rows = [
            (Section::Area, "Área", area_summary(&self.cfg.polygon)),
            (
                Section::Clicks,
                "Clics",
                format!(
                    "cada {} ± {}",
                    secs(self.cfg.click_interval),
                    secs(self.cfg.click_delta)
                ),
            ),
            (Section::Keyboard, "Teclado", keyboard_summary(&self.cfg)),
            (Section::Limit, "Duración", limit_summary(&self.cfg)),
            (
                Section::Hotkey,
                "Hotkey Start/Stop",
                pretty_hotkey(&self.cfg.hotkey),
            ),
        ];
        for (i, (sec, label, summary)) in rows.into_iter().enumerate() {
            let open = !locked && self.open == Some(sec);
            if Self::row(ui, p, label, &summary, open, locked, i == 0) {
                self.open = if open { None } else { Some(sec) };
            }
            if open {
                ui.add_space(2.0);
                match sec {
                    Section::Area => self.edit_area(ui, p),
                    Section::Clicks => interval_row(
                        ui,
                        p,
                        "Cada",
                        &mut self.cfg.click_interval,
                        &mut self.cfg.click_delta,
                    ),
                    Section::Keyboard => self.edit_keyboard(ui, p),
                    Section::Limit => self.edit_limit(ui, p),
                    Section::Hotkey => self.edit_hotkey(ui, p),
                }
                ui.add_space(14.0);
            }
        }
    }

    fn edit_area(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 96.0), Sense::hover());
        ui.painter().rect_filled(rect, 8.0, p.field);
        ui.painter()
            .rect_stroke(rect, 8, Stroke::new(1.0, p.line), StrokeKind::Inside);
        let screen = if self.cfg.screen[0] > 0.0 {
            vec2(self.cfg.screen[0], self.cfg.screen[1])
        } else {
            ui.input(|i| i.viewport().monitor_size)
                .unwrap_or(vec2(1920.0, 1080.0))
                * ui.ctx().pixels_per_point()
        };
        // Miniatura con la proporción del monitor, centrada en el hueco.
        let scale = ((rect.width() - 16.0) / screen.x).min((rect.height() - 16.0) / screen.y);
        let mon = egui::Rect::from_center_size(rect.center(), screen * scale);
        ui.painter()
            .rect_stroke(mon, 3, Stroke::new(1.0, p.line), StrokeKind::Inside);
        if self.cfg.polygon.len() >= 3 {
            let pts: Vec<_> = self
                .cfg
                .polygon
                .iter()
                .map(|q| mon.min + vec2(q[0] as f32, q[1] as f32) * scale)
                .collect();
            ui.painter().add(egui::Shape::convex_polygon(
                pts.clone(),
                theme::INDIGO.gamma_multiply(0.35),
                Stroke::NONE,
            ));
            ui.painter().add(egui::Shape::closed_line(
                pts,
                Stroke::new(1.5, theme::INDIGO),
            ));
        } else {
            ui.painter().text(
                mon.center(),
                Align2::CENTER_CENTER,
                "Sin área",
                FontId::proportional(12.0),
                p.mute,
            );
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Rectángulo (2 clics)").clicked() {
                self.begin_overlay(ui.ctx(), OverlayMode::Rect, Vec::new());
            }
            if ui.button("Polígono nuevo").clicked() {
                self.begin_overlay(ui.ctx(), OverlayMode::Polygon, Vec::new());
            }
            let has = !self.cfg.polygon.is_empty();
            if ui
                .add_enabled(has, egui::Button::new("Añadir puntos"))
                .clicked()
            {
                self.begin_overlay(ui.ctx(), OverlayMode::Polygon, self.cfg.polygon.clone());
            }
            if ui
                .add_enabled(
                    has,
                    egui::Button::new(RichText::new("Borrar").color(theme::RED)),
                )
                .clicked()
            {
                self.cfg.polygon.clear();
            }
        });
    }

    fn edit_keyboard(&mut self, ui: &mut egui::Ui, p: &Palette) {
        kit::segmented(
            ui,
            &mut self.cfg.kb_mode,
            &[
                (KbMode::None, "Nada"),
                (KbMode::Keys, "Teclas sueltas"),
                (KbMode::Text, "Texto"),
            ],
            p,
            34.0,
        );
        match self.cfg.kb_mode {
            KbMode::None => {
                ui.label(mute("Solo ratón: no se pulsa ninguna tecla.", p).small());
            }
            KbMode::Keys => {
                ui.horizontal(|ui| {
                    ui.label(mute("Teclas", p));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.keys).desired_width(f32::INFINITY),
                    );
                });
                interval_row(
                    ui,
                    p,
                    "Una cada",
                    &mut self.cfg.key_interval,
                    &mut self.cfg.key_delta,
                );
            }
            KbMode::Text => {
                ui.add(
                    egui::TextEdit::multiline(&mut self.cfg.text)
                        .hint_text("Una línea por vez; al acabar vuelve a la primera")
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8)),
                );
                interval_row(
                    ui,
                    p,
                    "Línea cada",
                    &mut self.cfg.line_interval,
                    &mut self.cfg.line_delta,
                );
                ui.horizontal(|ui| {
                    ui.label(mute("Velocidad", p));
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.wpm)
                            .range(5.0..=200.0)
                            .suffix(" ppm"),
                    );
                });
                for (label, value) in [
                    (
                        "Enter al final de cada línea",
                        &mut self.cfg.enter_after_line,
                    ),
                    ("Erratas que se corrigen", &mut self.cfg.typos),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            kit::toggle(ui, value)
                        });
                    });
                }
            }
        }
    }

    fn edit_limit(&mut self, ui: &mut egui::Ui, p: &Palette) {
        kit::segmented(
            ui,
            &mut self.cfg.limit_mode,
            &[
                (LimitMode::None, "Sin límite"),
                (LimitMode::Duration, "Durante"),
                (LimitMode::Until, "Hasta las"),
            ],
            p,
            34.0,
        );
        match self.cfg.limit_mode {
            LimitMode::None => {
                ui.label(mute("Sigue hasta que pulses Stop.", p).small());
            }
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
                    let two = |n: f64, _| format!("{n:02}");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.until_hour)
                            .range(0..=23)
                            .custom_formatter(two),
                    );
                    ui.label(":");
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.until_minute)
                            .range(0..=59)
                            .custom_formatter(two),
                    );
                    let now = Local::now();
                    if let Some(d) = sim::limit_duration(&self.cfg, &now) {
                        let m = d.as_secs() / 60;
                        let today = (now + chrono::Duration::from_std(d).unwrap_or_default())
                            .date_naive()
                            == now.date_naive();
                        let when = if today { "hoy" } else { "mañana" };
                        ui.label(
                            mute(
                                format!("{when} · dentro de {} h {:02} min", m / 60, m % 60),
                                p,
                            )
                            .small(),
                        );
                    }
                });
            }
        }
    }

    fn edit_hotkey(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.horizontal(|ui| {
            if self.capturing_hotkey {
                ui.label(
                    RichText::new("Pulsa la nueva combinación (Esc cancela)…").color(theme::INDIGO),
                );
            } else {
                kit::chip(
                    ui,
                    &pretty_hotkey(&self.cfg.hotkey),
                    vec2(64.0, 28.0),
                    p.line,
                    p.text,
                );
                if ui.button("Cambiar…").clicked() {
                    self.capturing_hotkey = true;
                    self.unregister_hotkey();
                }
            }
        });
        ui.label(mute("Funciona aunque la ventana esté minimizada.", p).small());
    }
}
