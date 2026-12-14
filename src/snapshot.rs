//! Solo para pruebas: guarda una captura de la ventana renderizada por la propia app y sale.
//! No depende de la pantalla (sirve con la sesión bloqueada).
//!
//! SIMULADOR_SNAPSHOT="ruta.bmp[;open=area|clics|teclado|duracion|hotkey][;start]" (start, solo en debug)

use eframe::egui::{self, Color32};
use std::io::Write;

use crate::view::Section;

const FRAMES_BEFORE_SHOT: u32 = 40;

pub struct Snapshot {
    path: String,
    frame: u32,
    pub open: Option<Section>,
    pub start: bool,
}

impl Snapshot {
    pub fn from_env() -> Option<Self> {
        let spec = std::env::var("SIMULADOR_SNAPSHOT").ok()?;
        let mut parts = spec.split(';');
        let mut snap = Snapshot {
            path: parts.next()?.to_string(),
            frame: 0,
            open: None,
            start: false,
        };
        for part in parts {
            match part {
                // Arrancar mueve el ratón de verdad: solo en compilación de depuración.
                "start" if cfg!(debug_assertions) => snap.start = true,
                "open=area" => snap.open = Some(Section::Area),
                "open=clics" => snap.open = Some(Section::Clicks),
                "open=teclado" => snap.open = Some(Section::Keyboard),
                "open=duracion" => snap.open = Some(Section::Limit),
                "open=hotkey" => snap.open = Some(Section::Hotkey),
                _ => {}
            }
        }
        Some(snap)
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        ctx.request_repaint();
        if self.frame == FRAMES_BEFORE_SHOT {
            let path = self.path.clone();
            ctx.request_screenshot(move |img| {
                let ok = write_bmp(&path, img.width(), img.height(), img.pixels()).is_ok();
                std::process::exit(if ok { 0 } else { 1 });
            });
        }
    }
}

fn write_bmp(path: &str, w: usize, h: usize, px: &[Color32]) -> std::io::Result<()> {
    let data = (w * h * 4) as u32;
    let mut out = Vec::with_capacity(54 + data as usize);
    out.extend_from_slice(b"BM");
    for v in [54 + data, 0, 54, 40] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(-(h as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    for v in [0u32, data, 2835, 2835, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for c in px {
        out.extend_from_slice(&[c.b(), c.g(), c.r(), 255]);
    }
    std::fs::File::create(path)?.write_all(&out)
}
