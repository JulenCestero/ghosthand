//! Motor de simulación: un hilo que mueve el ratón, hace clic y teclea, siempre de forma secuencial.

use enigo::{Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::geom;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum KbMode {
    None,
    Keys,
    Text,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub polygon: Vec<[i32; 2]>,
    pub click_interval: f64,
    pub click_delta: f64,
    pub kb_mode: KbMode,
    pub keys: String,
    pub key_interval: f64,
    pub key_delta: f64,
    pub text: String,
    pub line_interval: f64,
    pub line_delta: f64,
    pub wpm: f64,
    pub enter_after_line: bool,
    pub typos: bool,
    pub hotkey: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            polygon: Vec::new(),
            click_interval: 3.0,
            click_delta: 2.0,
            kb_mode: KbMode::None,
            keys: "abcdefghijklmnopqrstuvwxyz".into(),
            key_interval: 4.0,
            key_delta: 2.0,
            text: String::new(),
            line_interval: 20.0,
            line_delta: 10.0,
            wpm: 45.0,
            enter_after_line: true,
            typos: true,
            hotkey: "F6".into(),
        }
    }
}

/// Un solo hilo de simulación a la vez puede tocar ratón y teclado: si se reinicia rápido,
/// el hilo nuevo espera a que el viejo suelte el control y nunca se solapan un clic y un movimiento.
static INPUT: Mutex<()> = Mutex::new(());

const MIN_WAIT_S: f64 = 0.2;

pub struct Engine {
    running: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    pub status: Arc<Mutex<String>>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            status: Arc::new(Mutex::new("Detenido".into())),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn start(&self, cfg: Config) {
        if cfg.polygon.len() < 3 {
            *self.status.lock().unwrap() = "Define un área antes de empezar".into();
            return;
        }
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let my_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let worker = Worker {
            cfg,
            my_gen,
            running: self.running.clone(),
            generation: self.generation.clone(),
            status: self.status.clone(),
        };
        std::thread::spawn(move || worker.run());
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        *self.status.lock().unwrap() = "Detenido".into();
    }

    pub fn toggle(&self, cfg: Config) {
        if self.is_running() {
            self.stop();
        } else {
            self.start(cfg);
        }
    }
}

struct Worker {
    cfg: Config,
    my_gen: u64,
    running: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    status: Arc<Mutex<String>>,
}

fn jitter(base: f64, delta: f64) -> Duration {
    let s = base + (fastrand::f64() * 2.0 - 1.0) * delta;
    Duration::from_secs_f64(s.max(MIN_WAIT_S))
}

fn rand_range(a: f64, b: f64) -> f64 {
    a + fastrand::f64() * (b - a)
}

impl Worker {
    fn alive(&self) -> bool {
        self.running.load(Ordering::SeqCst) && self.generation.load(Ordering::SeqCst) == self.my_gen
    }

    fn set_status(&self, s: impl Into<String>) {
        // alive() bajo el lock: Stop escribe "Detenido" con el lock y no lo pisa un estado viejo.
        let mut status = self.status.lock().unwrap();
        if self.alive() {
            *status = s.into();
        }
    }

    /// Duerme en trozos cortos para que Stop responda al momento. Devuelve false si hay que parar.
    fn sleep(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        while self.alive() {
            let now = Instant::now();
            if now >= end {
                return true;
            }
            std::thread::sleep((end - now).min(Duration::from_millis(30)));
        }
        false
    }

    fn sleep_s(&self, s: f64) -> bool {
        self.sleep(Duration::from_secs_f64(s))
    }

    fn run(self) {
        let _guard = INPUT.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = self.run_inner() {
            *self.status.lock().unwrap() = format!("Error: {e}");
            if self.generation.load(Ordering::SeqCst) == self.my_gen {
                self.running.store(false, Ordering::SeqCst);
            }
        }
    }

    fn run_inner(&self) -> Result<(), String> {
        let mut enigo = Enigo::new(&Settings::default()).map_err(|e| e.to_string())?;
        let lines: Vec<String> = self
            .cfg
            .text
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect();
        let keys: Vec<char> = self
            .cfg
            .keys
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let kb_active = match self.cfg.kb_mode {
            KbMode::None => false,
            KbMode::Keys => !keys.is_empty(),
            KbMode::Text => !lines.is_empty(),
        };
        let (kb_base, kb_delta) = match self.cfg.kb_mode {
            KbMode::Text => (self.cfg.line_interval, self.cfg.line_delta),
            _ => (self.cfg.key_interval, self.cfg.key_delta),
        };
        let mut line_idx = 0;
        let mut next_click = Instant::now() + Duration::from_millis(300);
        let mut next_kb = Instant::now() + jitter(kb_base, kb_delta);
        self.set_status("En marcha");

        while self.alive() {
            let next = if kb_active {
                next_click.min(next_kb)
            } else {
                next_click
            };
            if !self.sleep(next.saturating_duration_since(Instant::now())) {
                break;
            }
            if next == next_click {
                self.move_and_click(&mut enigo)?;
                next_click = Instant::now() + jitter(self.cfg.click_interval, self.cfg.click_delta);
                continue;
            }
            // El intervalo cuenta desde que empieza la acción, no desde que acaba la línea.
            let kb_started = Instant::now();
            match self.cfg.kb_mode {
                KbMode::Keys => {
                    let c = keys[fastrand::usize(..keys.len())];
                    enigo.text(&c.to_string()).map_err(|e| e.to_string())?;
                    self.set_status(format!("Tecla '{c}'"));
                }
                KbMode::Text => {
                    self.set_status(format!(
                        "Escribiendo línea {}/{}",
                        line_idx + 1,
                        lines.len()
                    ));
                    self.type_line(&mut enigo, &lines[line_idx])?;
                    line_idx = (line_idx + 1) % lines.len();
                }
                KbMode::None => {}
            }
            next_kb = kb_started + jitter(kb_base, kb_delta);
        }
        Ok(())
    }

    fn move_and_click(&self, enigo: &mut Enigo) -> Result<(), String> {
        let poly = &self.cfg.polygon;
        let (cx, cy) = enigo.location().map_err(|e| e.to_string())?;
        let from = (cx as f64, cy as f64);
        // Si el cursor está fuera del área (al arrancar), el primer viaje no puede quedarse dentro.
        let check = geom::contains(poly, from);
        let mut route = None;
        for _ in 0..20 {
            let target = geom::random_point(poly).ok_or("área sin puntos válidos")?;
            let to = (target.0 as f64, target.1 as f64);
            let dist = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
            let duration = rand_range(0.25, 0.6) + dist / rand_range(900.0, 1600.0);
            let steps = ((duration * 100.0) as usize).max(10);
            if let Some(pts) = geom::path(poly, from, to, steps, check) {
                route = Some((target, pts, duration));
                break;
            }
        }
        let Some((target, pts, duration)) = route else {
            return Ok(());
        };

        let step = Duration::from_secs_f64(duration / pts.len() as f64);
        for (x, y) in pts {
            if !self.alive() {
                return Ok(());
            }
            enigo
                .move_mouse(x, y, Coordinate::Abs)
                .map_err(|e| e.to_string())?;
            std::thread::sleep(step);
        }
        // El clic llega solo cuando el movimiento ha terminado: pausa de asentamiento y cursor quieto.
        if !self.sleep_s(rand_range(0.15, 0.45)) {
            return Ok(());
        }
        let here = enigo.location().map_err(|e| e.to_string())?;
        if here != target {
            self.set_status("Clic omitido: el ratón se ha movido");
            return Ok(());
        }
        enigo
            .button(Button::Left, Direction::Press)
            .map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_secs_f64(rand_range(0.05, 0.14)));
        enigo
            .button(Button::Left, Direction::Release)
            .map_err(|e| e.to_string())?;
        self.set_status(format!("Clic en ({}, {})", target.0, target.1));
        Ok(())
    }

    fn type_line(&self, enigo: &mut Enigo, line: &str) -> Result<(), String> {
        let char_s = 60.0 / (self.cfg.wpm.max(5.0) * 5.0);
        for c in line.chars() {
            if !self.alive() {
                return Ok(());
            }
            if self.cfg.typos && c.is_alphabetic() && fastrand::f64() < 0.03 {
                let wrong = (b'a' + fastrand::u8(..26)) as char;
                enigo.text(&wrong.to_string()).map_err(|e| e.to_string())?;
                // Sin comprobar Stop aquí: la errata se corrige siempre antes de parar.
                std::thread::sleep(Duration::from_secs_f64(rand_range(0.15, 0.45)));
                enigo
                    .key(Key::Backspace, Direction::Click)
                    .map_err(|e| e.to_string())?;
                self.sleep_s(rand_range(0.08, 0.2));
            }
            enigo.text(&c.to_string()).map_err(|e| e.to_string())?;
            let mut pause = char_s * rand_range(0.5, 1.6);
            if c == ' ' {
                pause += rand_range(0.0, 0.12);
            }
            if ".,;:!?".contains(c) {
                pause += rand_range(0.2, 0.5);
            }
            if fastrand::f64() < 0.03 {
                pause += rand_range(0.4, 1.2); // pausa para pensar
            }
            self.sleep_s(pause);
        }
        if self.cfg.enter_after_line && self.alive() {
            enigo
                .key(Key::Return, Direction::Click)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
