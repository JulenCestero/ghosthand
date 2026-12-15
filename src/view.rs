//! Main window: a status card with a progress ring, and the settings as an accordion.

use chrono::Local;
use eframe::egui::{
    self, Align, Align2, FontId, Layout, Margin, RichText, Sense, Stroke, StrokeKind, pos2, vec2,
};
use std::f32::consts::TAU;
use std::time::Duration;

use crate::i18n::Lang;
use crate::kit::{self, Fill};
use crate::sim::{self, Config, KbMode, LimitMode, Status};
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

fn hms(total: i64) -> String {
    let t = total.max(0);
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}

fn pretty_hotkey(l: Lang, h: &str) -> String {
    h.split('+')
        .map(|t| match t.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_string(),
            "alt" => "Alt".to_string(),
            "shift" => l.pick("Shift", "Mayús").to_string(),
            _ => t
                .trim_start_matches("Key")
                .trim_start_matches("Digit")
                .to_string(),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Width and height when the polygon is an axis-aligned rectangle.
fn rect_size(poly: &[[i32; 2]]) -> Option<(i32, i32)> {
    let xs: std::collections::BTreeSet<i32> = poly.iter().map(|p| p[0]).collect();
    let ys: std::collections::BTreeSet<i32> = poly.iter().map(|p| p[1]).collect();
    (poly.len() == 4 && xs.len() == 2 && ys.len() == 2).then(|| {
        (
            xs.iter().next_back().unwrap() - xs.iter().next().unwrap(),
            ys.iter().next_back().unwrap() - ys.iter().next().unwrap(),
        )
    })
}

fn area_summary(l: Lang, poly: &[[i32; 2]]) -> String {
    match (poly.len(), rect_size(poly)) {
        (0, _) => l.pick("not set", "sin definir").into(),
        (_, Some((w, h))) => format!("{} · {w} × {h} px", l.pick("rectangle", "rectángulo")),
        (n, None) => format!(
            "{} · {n} {}",
            l.pick("polygon", "polígono"),
            l.pick("vertices", "vértices")
        ),
    }
}

fn limit_summary(cfg: &Config) -> String {
    let l = cfg.lang;
    match cfg.limit_mode {
        LimitMode::None => l.pick("no limit", "sin límite").into(),
        LimitMode::Duration => {
            let span = match (cfg.limit_hours, cfg.limit_minutes) {
                (0, m) => format!("{m} min"),
                (h, 0) => format!("{h} h"),
                (h, m) => format!("{h} h {m} min"),
            };
            format!("{} {span}", l.pick("for", "durante"))
        }
        LimitMode::Until => format!(
            "{} {:02}:{:02}",
            l.pick("until", "hasta las"),
            cfg.until_hour,
            cfg.until_minute
        ),
    }
}

fn keyboard_summary(cfg: &Config) -> String {
    let l = cfg.lang;
    match cfg.kb_mode {
        KbMode::None => l.pick("off", "nada").into(),
        KbMode::Keys => format!(
            "{} {}",
            l.pick("random keys · every", "teclas sueltas · cada"),
            l.secs(cfg.key_interval)
        ),
        KbMode::Text => {
            let n = cfg.text.lines().filter(|t| !t.trim().is_empty()).count();
            match l {
                Lang::En => format!("text · {n} lines · {:.0} wpm", cfg.wpm),
                Lang::Es => format!("texto · {n} líneas · {:.0} ppm", cfg.wpm),
            }
        }
    }
}

fn mute(text: impl Into<String>, p: &Palette) -> RichText {
    RichText::new(text).color(p.mute)
}

fn secs_field(ui: &mut egui::Ui, l: Lang, v: &mut f64, min: f64) {
    ui.add(
        egui::DragValue::new(v)
            .range(min..=3600.0)
            .speed(0.1)
            .custom_formatter(move |n, _| l.secs(n))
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

fn interval_row(
    ui: &mut egui::Ui,
    p: &Palette,
    l: Lang,
    label: &str,
    base: &mut f64,
    delta: &mut f64,
) {
    ui.horizontal(|ui| {
        ui.label(mute(label, p));
        secs_field(ui, l, base, 0.2);
        ui.label(mute("±", p));
        secs_field(ui, l, delta, 0.0);
        let lo = (*base - *delta).max(0.2);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let range = match l {
                Lang::En => format!("between {} and {}", l.secs(lo), l.secs(*base + *delta)),
                Lang::Es => format!("entre {} y {}", l.secs(lo), l.secs(*base + *delta)),
            };
            ui.label(mute(range, p).small());
        });
    });
}

impl App {
    pub(crate) fn controls(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(self.cfg.theme);
        let l = self.cfg.lang;
        let running = self.engine.is_running();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Ghosthand")
                    .family(theme::semibold())
                    .size(15.0),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.allocate_ui(vec2(150.0, 30.0), |ui| {
                    kit::segmented(
                        ui,
                        &mut self.cfg.theme,
                        &[
                            (Theme::Dark, l.pick("Dark", "Oscuro")),
                            (Theme::Light, l.pick("Light", "Claro")),
                        ],
                        &p,
                        30.0,
                    );
                });
                ui.allocate_ui(vec2(84.0, 30.0), |ui| {
                    kit::segmented(
                        ui,
                        &mut self.cfg.lang,
                        &[(Lang::En, "EN"), (Lang::Es, "ES")],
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
            let key = pretty_hotkey(l, &self.cfg.hotkey);
            mute(
                match l {
                    Lang::En => format!(
                        "Settings are locked while it runs. Press Stop or {key} to change them."
                    ),
                    Lang::Es => format!(
                        "Ajustes bloqueados mientras corre. Pulsa Stop o {key} para cambiarlos."
                    ),
                },
                &p,
            )
        } else {
            mute(
                l.pick("Click a row to change it.", "Toca una fila para cambiarla."),
                &p,
            )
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
        let l = self.cfg.lang;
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
                            let title = if running {
                                l.pick("Running", "En marcha")
                            } else {
                                l.pick("Stopped", "Detenido")
                            };
                            ui.label(RichText::new(title).family(theme::semibold()).size(18.0));
                        });
                        let window = *self.engine.window.lock().unwrap();
                        let (l1, l2) = if running {
                            let end = window
                                .and_then(|w| w.ends)
                                .map(|e| {
                                    format!(
                                        "{} {}",
                                        l.pick("Ends at", "Termina a las"),
                                        e.format("%H:%M")
                                    )
                                })
                                .unwrap_or_else(|| {
                                    l.pick("No time limit", "Sin límite de tiempo").into()
                                });
                            let last = if status == Status::Running {
                                l.pick(
                                    "Getting ready for the first click…",
                                    "Preparando el primer clic…",
                                )
                                .to_string()
                            } else {
                                l.status(&status)
                            };
                            (end, last)
                        } else {
                            let first = if status == Status::Stopped {
                                l.pick("Ready to start", "Listo para empezar").to_string()
                            } else {
                                l.status(&status)
                            };
                            let kind = match self.cfg.polygon.len() {
                                0 => l.pick("No area", "Sin área"),
                                _ if rect_size(&self.cfg.polygon).is_some() => {
                                    l.pick("Rectangle", "Rectángulo")
                                }
                                _ => l.pick("Polygon", "Polígono"),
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
                        &pretty_hotkey(l, &self.cfg.hotkey),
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
        let l = self.cfg.lang;
        let now = Local::now();
        let (frac, start, big, small) = match (*self.engine.window.lock().unwrap(), running) {
            (Some(w), true) => match w.ends {
                Some(end) => {
                    let total = (end - w.started).num_milliseconds().max(1) as f32;
                    let left = (end - now).num_milliseconds().max(0) as f32;
                    (
                        left / total,
                        0.0,
                        hms((end - now).num_seconds()),
                        l.pick("left", "quedan"),
                    )
                }
                None => (
                    0.25,
                    ui.input(|i| i.time) as f32 * 1.6 % TAU,
                    hms((now - w.started).num_seconds()),
                    l.pick("elapsed", "en marcha"),
                ),
            },
            _ => match sim::limit_duration(&self.cfg, &now) {
                None => (0.0, 0.0, "∞".to_string(), l.pick("no limit", "sin límite")),
                Some(d) => (0.0, 0.0, hms(d.as_secs() as i64), l.pick("total", "durará")),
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

    /// One accordion row. Returns true when it was clicked.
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
        let l = self.cfg.lang;
        let rows = [
            (
                Section::Area,
                l.pick("Area", "Área"),
                area_summary(l, &self.cfg.polygon),
            ),
            (
                Section::Clicks,
                l.pick("Clicks", "Clics"),
                format!(
                    "{} {} ± {}",
                    l.pick("every", "cada"),
                    l.secs(self.cfg.click_interval),
                    l.secs(self.cfg.click_delta)
                ),
            ),
            (
                Section::Keyboard,
                l.pick("Keyboard", "Teclado"),
                keyboard_summary(&self.cfg),
            ),
            (
                Section::Limit,
                l.pick("Duration", "Duración"),
                limit_summary(&self.cfg),
            ),
            (
                Section::Hotkey,
                l.pick("Start/Stop hotkey", "Hotkey Start/Stop"),
                pretty_hotkey(l, &self.cfg.hotkey),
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
                        l,
                        l.pick("Every", "Cada"),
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
        let l = self.cfg.lang;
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
        // Thumbnail with the aspect ratio of the monitor, centered in the box.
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
                l.pick("No area", "Sin área"),
                FontId::proportional(12.0),
                p.mute,
            );
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(l.pick("Rectangle (2 clicks)", "Rectángulo (2 clics)"))
                .clicked()
            {
                self.begin_overlay(ui.ctx(), OverlayMode::Rect, Vec::new());
            }
            if ui.button(l.pick("New polygon", "Polígono nuevo")).clicked() {
                self.begin_overlay(ui.ctx(), OverlayMode::Polygon, Vec::new());
            }
            let has = !self.cfg.polygon.is_empty();
            if ui
                .add_enabled(
                    has,
                    egui::Button::new(l.pick("Add points", "Añadir puntos")),
                )
                .clicked()
            {
                self.begin_overlay(ui.ctx(), OverlayMode::Polygon, self.cfg.polygon.clone());
            }
            if ui
                .add_enabled(
                    has,
                    egui::Button::new(RichText::new(l.pick("Clear", "Borrar")).color(theme::RED)),
                )
                .clicked()
            {
                self.cfg.polygon.clear();
            }
        });
    }

    fn edit_keyboard(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let l = self.cfg.lang;
        kit::segmented(
            ui,
            &mut self.cfg.kb_mode,
            &[
                (KbMode::None, l.pick("Off", "Nada")),
                (KbMode::Keys, l.pick("Random keys", "Teclas sueltas")),
                (KbMode::Text, l.pick("Text", "Texto")),
            ],
            p,
            34.0,
        );
        match self.cfg.kb_mode {
            KbMode::None => {
                ui.label(
                    mute(
                        l.pick(
                            "Mouse only: no keys are pressed.",
                            "Solo ratón: no se pulsa ninguna tecla.",
                        ),
                        p,
                    )
                    .small(),
                );
            }
            KbMode::Keys => {
                ui.horizontal(|ui| {
                    ui.label(mute(l.pick("Keys", "Teclas"), p));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.cfg.keys).desired_width(f32::INFINITY),
                    );
                });
                interval_row(
                    ui,
                    p,
                    l,
                    l.pick("One every", "Una cada"),
                    &mut self.cfg.key_interval,
                    &mut self.cfg.key_delta,
                );
            }
            KbMode::Text => {
                ui.add(
                    egui::TextEdit::multiline(&mut self.cfg.text)
                        .hint_text(l.pick(
                            "One line at a time; it starts over after the last one",
                            "Una línea por vez; al acabar vuelve a la primera",
                        ))
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .margin(Margin::symmetric(10, 8)),
                );
                interval_row(
                    ui,
                    p,
                    l,
                    l.pick("Line every", "Línea cada"),
                    &mut self.cfg.line_interval,
                    &mut self.cfg.line_delta,
                );
                ui.horizontal(|ui| {
                    ui.label(mute(l.pick("Speed", "Velocidad"), p));
                    ui.add(
                        egui::DragValue::new(&mut self.cfg.wpm)
                            .range(5.0..=200.0)
                            .suffix(l.pick(" wpm", " ppm")),
                    );
                });
                for (label, value) in [
                    (
                        l.pick(
                            "Press Enter after each line",
                            "Enter al final de cada línea",
                        ),
                        &mut self.cfg.enter_after_line,
                    ),
                    (
                        l.pick("Make typos and correct them", "Erratas que se corrigen"),
                        &mut self.cfg.typos,
                    ),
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
        let l = self.cfg.lang;
        kit::segmented(
            ui,
            &mut self.cfg.limit_mode,
            &[
                (LimitMode::None, l.pick("No limit", "Sin límite")),
                (LimitMode::Duration, l.pick("For", "Durante")),
                (LimitMode::Until, l.pick("Until", "Hasta las")),
            ],
            p,
            34.0,
        );
        match self.cfg.limit_mode {
            LimitMode::None => {
                ui.label(
                    mute(
                        l.pick("Runs until you press Stop.", "Sigue hasta que pulses Stop."),
                        p,
                    )
                    .small(),
                );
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
                        let (h, mm) = (m / 60, m % 60);
                        let text = match (l, today) {
                            (Lang::En, true) => format!("today · in {h} h {mm:02} min"),
                            (Lang::En, false) => format!("tomorrow · in {h} h {mm:02} min"),
                            (Lang::Es, true) => format!("hoy · dentro de {h} h {mm:02} min"),
                            (Lang::Es, false) => format!("mañana · dentro de {h} h {mm:02} min"),
                        };
                        ui.label(mute(text, p).small());
                    }
                });
            }
        }
    }

    fn edit_hotkey(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let l = self.cfg.lang;
        ui.horizontal(|ui| {
            if self.capturing_hotkey {
                ui.label(
                    RichText::new(l.pick(
                        "Press the new key combination (Esc cancels)…",
                        "Pulsa la nueva combinación (Esc cancela)…",
                    ))
                    .color(theme::INDIGO),
                );
            } else {
                kit::chip(
                    ui,
                    &pretty_hotkey(l, &self.cfg.hotkey),
                    vec2(64.0, 28.0),
                    p.line,
                    p.text,
                );
                if ui.button(l.pick("Change…", "Cambiar…")).clicked() {
                    self.capturing_hotkey = true;
                    self.unregister_hotkey();
                }
            }
        });
        ui.label(
            mute(
                l.pick(
                    "Works even when the window is minimized.",
                    "Funciona aunque la ventana esté minimizada.",
                ),
                p,
            )
            .small(),
        );
    }
}
