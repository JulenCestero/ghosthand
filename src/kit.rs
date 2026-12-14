//! Piezas visuales propias: degradados, anillo de progreso, control segmentado, interruptor y chips.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Mesh, Pos2, Rect, Response, Sense, Shape, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};
use std::f32::consts::{FRAC_PI_2, TAU};

use crate::theme::{self, Palette};

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// Rectángulo redondeado con degradado diagonal (de arriba-izquierda a abajo-derecha).
pub fn gradient_rect(rect: Rect, radius: f32, a: Color32, b: Color32) -> Shape {
    const STEPS: usize = 6;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -FRAC_PI_2),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), FRAC_PI_2),
        (pos2(rect.left() + r, rect.top() + r), std::f32::consts::PI),
    ];
    let color_at = |p: Pos2| {
        let t = ((p.x - rect.left()) / rect.width() + (p.y - rect.top()) / rect.height()) / 2.0;
        lerp(a, b, t)
    };
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.center(), color_at(rect.center()));
    for (c, start) in corners {
        for i in 0..=STEPS {
            let ang = start + FRAC_PI_2 * i as f32 / STEPS as f32;
            let p = c + vec2(ang.cos(), ang.sin()) * r;
            mesh.colored_vertex(p, color_at(p));
        }
    }
    let n = mesh.vertices.len() as u32;
    for i in 1..n {
        mesh.add_triangle(0, i, if i + 1 < n { i + 1 } else { 1 });
    }
    Shape::mesh(mesh)
}

/// Anillo: pista completa y arco de "frac" (0..1) desde "start" (radianes, 0 = arriba), de turquesa a índigo.
pub fn ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    width: f32,
    frac: f32,
    start: f32,
    track: Color32,
) {
    painter.circle_stroke(center, radius, Stroke::new(width, track));
    let frac = frac.clamp(0.0, 1.0);
    if frac <= 0.0 {
        return;
    }
    let n = ((frac * 120.0) as usize).max(2);
    let at = |t: f32| {
        let ang = start - FRAC_PI_2 + TAU * frac * t;
        center + vec2(ang.cos(), ang.sin()) * radius
    };
    for i in 0..n {
        let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
        let color = lerp(theme::TEAL, theme::INDIGO, t0);
        painter.line_segment([at(t0), at(t1)], Stroke::new(width, color));
    }
    painter.circle_filled(at(0.0), width / 2.0, theme::TEAL);
    painter.circle_filled(at(1.0), width / 2.0, lerp(theme::TEAL, theme::INDIGO, 1.0));
}

/// Control segmentado para opciones excluyentes. Devuelve true si cambió.
pub fn segmented<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    opts: &[(T, &str)],
    p: &Palette,
    height: f32,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().rect_filled(rect, 9.0, p.seg);
    let inner = rect.shrink(3.0);
    let w = inner.width() / opts.len() as f32;
    let mut changed = false;
    for (i, (v, label)) in opts.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(inner.left() + w * i as f32, inner.top()),
            vec2(w, inner.height()),
        );
        let resp = ui.interact(r, ui.scope_id().with(("seg", i, label)), Sense::click());
        let on = *value == *v;
        if on {
            ui.painter().rect_filled(r, 7.0, p.seg_on);
        } else if resp.hovered() {
            ui.painter()
                .rect_filled(r, 7.0, p.seg_on.gamma_multiply(0.5));
        }
        let (font, color) = if on {
            (FontId::new(13.0, theme::semibold()), p.text)
        } else {
            (FontId::proportional(13.0), p.mute)
        };
        ui.painter()
            .text(r.center(), Align2::CENTER_CENTER, *label, font, color);
        if resp.clicked() && !on {
            *value = *v;
            changed = true;
        }
    }
    changed
}

pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let off = ui.visuals().widgets.inactive.bg_stroke.color;
    ui.painter()
        .rect_filled(rect, 10.0, lerp(off, theme::TEAL, t));
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
    ui.painter()
        .circle_filled(pos2(x, rect.center().y), 8.0, Color32::WHITE);
    resp
}

pub enum Fill {
    Gradient(Color32, Color32),
    Solid(Color32),
}

/// Botón grande pintado a mano (Start/Stop).
pub fn big_button(ui: &mut egui::Ui, size: Vec2, label: &str, fill: Fill) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = if resp.hovered() { 1.08 } else { 1.0 };
    let shape = match fill {
        Fill::Gradient(a, b) => {
            gradient_rect(rect, 12.0, a.gamma_multiply(hover), b.gamma_multiply(hover))
        }
        Fill::Solid(c) => Shape::rect_filled(rect, 12.0, c.gamma_multiply(hover)),
    };
    ui.painter().add(shape);
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(15.0, theme::semibold()),
        Color32::WHITE,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn chip(
    ui: &mut egui::Ui,
    text: &str,
    size: Vec2,
    stroke: Color32,
    color: Color32,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(12),
        Stroke::new(1.0, stroke),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(13.0),
        color,
    );
    resp
}
