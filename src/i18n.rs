//! Interface language: English or Spanish, with the system language as the default.

use serde::{Deserialize, Serialize};

use crate::sim::Status;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    /// Spanish when the Windows display language is Spanish, English otherwise.
    pub fn system() -> Self {
        match sys_locale::get_locale() {
            Some(l) if l.to_ascii_lowercase().starts_with("es") => Lang::Es,
            _ => Lang::En,
        }
    }

    pub fn pick(self, en: &'static str, es: &'static str) -> &'static str {
        match self {
            Lang::En => en,
            Lang::Es => es,
        }
    }

    /// Seconds with one decimal, with the decimal separator of the language.
    pub fn secs(self, n: f64) -> String {
        let s = format!("{n:.1} s");
        match self {
            Lang::En => s,
            Lang::Es => s.replace('.', ","),
        }
    }

    pub fn status(self, s: &Status) -> String {
        let es = self == Lang::Es;
        match s {
            Status::Stopped => self.pick("Stopped", "Detenido").into(),
            Status::Running => self.pick("Running", "En marcha").into(),
            Status::NeedArea => self
                .pick(
                    "Define an area before you start",
                    "Define un área antes de empezar",
                )
                .into(),
            Status::ZeroDuration => self
                .pick(
                    "The duration must be more than 0",
                    "La duración tiene que ser mayor que 0",
                )
                .into(),
            Status::Key(c) if es => format!("Tecla '{c}'"),
            Status::Key(c) => format!("Key '{c}'"),
            Status::Typing { line, total } if es => format!("Escribiendo línea {line}/{total}"),
            Status::Typing { line, total } => format!("Typing line {line}/{total}"),
            Status::Clicked(x, y) if es => format!("Clic en ({x}, {y})"),
            Status::Clicked(x, y) => format!("Click at ({x}, {y})"),
            Status::ClickSkipped => self
                .pick(
                    "Click skipped: the mouse moved",
                    "Clic omitido: el ratón se ha movido",
                )
                .into(),
            Status::Finished(t) if es => format!("Terminado a las {}", t.format("%H:%M")),
            Status::Finished(t) => format!("Finished at {}", t.format("%H:%M")),
            Status::Error(e) => format!("Error: {e}"),
            Status::CaptureFailed(e) if es => format!("No se pudo capturar la pantalla: {e}"),
            Status::CaptureFailed(e) => format!("Could not capture the screen: {e}"),
        }
    }
}
