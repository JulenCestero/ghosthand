//! Simulation engine: one thread that moves the mouse, clicks and types, always one action at a time.

use enigo::{Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::{DateTime, Local, NaiveTime, TimeZone};

use crate::geom;
use crate::i18n::Lang;
use crate::theme::Theme;

/// What the engine is doing. The window shows it in the selected language.
#[derive(Clone, PartialEq)]
pub enum Status {
    Stopped,
    Running,
    NeedArea,
    ZeroDuration,
    Key(char),
    Typing { line: usize, total: usize },
    Clicked(i32, i32),
    ClickSkipped,
    Finished(DateTime<Local>),
    Error(String),
    CaptureFailed(String),
}

/// Start of the current run and, if it has a limit, its end time.
#[derive(Clone, Copy)]
pub struct RunWindow {
    pub started: DateTime<Local>,
    pub ends: Option<DateTime<Local>>,
}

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
    pub limit_mode: LimitMode,
    pub limit_hours: u32,
    pub limit_minutes: u32,
    pub until_hour: u32,
    pub until_minute: u32,
    pub theme: Theme,
    pub lang: Lang,
    /// Size in pixels of the monitor where the area was drawn, for the thumbnail.
    pub screen: [f32; 2],
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LimitMode {
    None,
    Duration,
    Until,
}

/// How long the simulation lasts if it starts at `now`. None means no limit.
pub fn limit_duration<Tz: TimeZone>(cfg: &Config, now: &DateTime<Tz>) -> Option<Duration> {
    match cfg.limit_mode {
        LimitMode::None => None,
        LimitMode::Duration => Some(Duration::from_secs(
            u64::from(cfg.limit_hours) * 3600 + u64::from(cfg.limit_minutes) * 60,
        )),
        LimitMode::Until => Some(until(now, cfg.until_hour, cfg.until_minute)),
    }
}

/// Real time until the clock next shows h:m. It uses time-zone-aware dates, so a daylight
/// saving change does not move the end by one hour.
fn until<Tz: TimeZone>(now: &DateTime<Tz>, h: u32, m: u32) -> Duration {
    let time = NaiveTime::from_hms_opt(h, m, 0).unwrap_or(NaiveTime::MIN);
    let mut date = now.date_naive();
    for _ in 0..3 {
        let target = now
            .timezone()
            .from_local_datetime(&date.and_time(time))
            .earliest();
        if let Some(t) = target.filter(|t| t > now) {
            return (t - now.clone()).to_std().unwrap_or_default();
        }
        date = date.succ_opt().unwrap_or(date);
    }
    Duration::from_secs(24 * 3600)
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
            limit_mode: LimitMode::None,
            limit_hours: 1,
            limit_minutes: 0,
            until_hour: 18,
            until_minute: 0,
            theme: Theme::Dark,
            lang: Lang::system(),
            screen: [0.0, 0.0],
        }
    }
}

/// Only one simulation thread at a time can use the mouse and keyboard. After a quick restart the
/// new thread waits for the old one to let go, so a click and a movement never overlap.
static INPUT: Mutex<()> = Mutex::new(());

const MIN_WAIT_S: f64 = 0.2;

pub struct Engine {
    running: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    pub status: Arc<Mutex<Status>>,
    pub window: Arc<Mutex<Option<RunWindow>>>,
}

impl Engine {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            status: Arc::new(Mutex::new(Status::Stopped)),
            window: Arc::new(Mutex::new(None)),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn start(&self, cfg: Config) {
        if cfg.polygon.len() < 3 {
            *self.status.lock().unwrap() = Status::NeedArea;
            return;
        }
        let now = Local::now();
        let limit = limit_duration(&cfg, &now);
        if limit == Some(Duration::ZERO) {
            *self.status.lock().unwrap() = Status::ZeroDuration;
            return;
        }
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        *self.window.lock().unwrap() = Some(RunWindow {
            started: now,
            ends: limit
                .and_then(|d| chrono::Duration::from_std(d).ok())
                .map(|d| now + d),
        });
        let my_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let worker = Worker {
            cfg,
            my_gen,
            limit,
            deadline: None,
            running: self.running.clone(),
            generation: self.generation.clone(),
            status: self.status.clone(),
        };
        std::thread::spawn(move || worker.run());
    }

    pub fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        *self.status.lock().unwrap() = Status::Stopped;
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
    limit: Option<Duration>,
    deadline: Option<Instant>,
    running: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    status: Arc<Mutex<Status>>,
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
        self.running.load(Ordering::SeqCst)
            && self.generation.load(Ordering::SeqCst) == self.my_gen
            && !self.expired()
    }

    fn expired(&self) -> bool {
        self.deadline.is_some_and(|d| Instant::now() >= d)
    }

    fn set_status(&self, s: Status) {
        // alive() runs under the lock: Stop writes Stopped with the lock held, so an old status cannot overwrite it.
        let mut status = self.status.lock().unwrap();
        if self.alive() {
            *status = s;
        }
    }

    /// Sleeps in short chunks so that Stop responds at once. Returns false if the thread must stop.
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

    fn run(mut self) {
        let _guard = INPUT.lock().unwrap_or_else(|e| e.into_inner());
        // The limit counts from when this thread gets control, not from when Start was pressed.
        self.deadline = self.limit.map(|d| Instant::now() + d);
        #[cfg(target_os = "macos")]
        self.area_in_display_points();
        let result = self.run_inner();
        let mut status = self.status.lock().unwrap();
        if self.generation.load(Ordering::SeqCst) != self.my_gen
            || !self.running.load(Ordering::SeqCst)
        {
            return;
        }
        match result {
            Err(e) => *status = Status::Error(e),
            Ok(()) if self.expired() => *status = Status::Finished(Local::now()),
            Ok(()) => return,
        }
        self.running.store(false, Ordering::SeqCst);
    }

    /// macOS moves the mouse in points, but the area is stored in screen pixels (twice as many on
    /// Retina displays). Converts the area to points with the ratio of the two sizes.
    #[cfg(target_os = "macos")]
    fn area_in_display_points(&mut self) {
        let Ok(enigo) = Enigo::new(&Settings::default()) else {
            return;
        };
        let Ok((width, _)) = enigo.main_display() else {
            return;
        };
        if self.cfg.screen[0] <= 0.0 || width <= 0 {
            return;
        }
        let k = f64::from(width) / f64::from(self.cfg.screen[0]);
        for p in &mut self.cfg.polygon {
            *p = p.map(|v| (f64::from(v) * k).round() as i32);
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
        self.set_status(Status::Running);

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
            // The interval counts from the start of the action, not from the end of the line.
            let kb_started = Instant::now();
            match self.cfg.kb_mode {
                KbMode::Keys => {
                    let c = keys[fastrand::usize(..keys.len())];
                    enigo.text(&c.to_string()).map_err(|e| e.to_string())?;
                    self.set_status(Status::Key(c));
                }
                KbMode::Text => {
                    self.set_status(Status::Typing {
                        line: line_idx + 1,
                        total: lines.len(),
                    });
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
        // If the cursor starts outside the area, the first trip cannot stay inside it.
        let check = geom::contains(poly, from);
        let mut route = None;
        for _ in 0..20 {
            let target = geom::random_point(poly).ok_or("the area has no valid points")?;
            let to = (target.0 as f64, target.1 as f64);
            let dist = geom::distance(from, to);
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
        // The click comes only after the movement ends: a settle pause, and the cursor must be still.
        if !self.sleep_s(rand_range(0.15, 0.45)) {
            return Ok(());
        }
        let here = enigo.location().map_err(|e| e.to_string())?;
        if here != target {
            self.set_status(Status::ClickSkipped);
            return Ok(());
        }
        enigo
            .button(Button::Left, Direction::Press)
            .map_err(|e| e.to_string())?;
        std::thread::sleep(Duration::from_secs_f64(rand_range(0.05, 0.14)));
        enigo
            .button(Button::Left, Direction::Release)
            .map_err(|e| e.to_string())?;
        self.set_status(Status::Clicked(target.0, target.1));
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
                // No Stop check here: the typo is always corrected before the thread stops.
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
                pause += rand_range(0.4, 1.2); // a pause to think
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

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn at(h: u32, m: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(3600)
            .unwrap()
            .with_ymd_and_hms(2026, 12, 14, h, m, 0)
            .unwrap()
    }

    fn until_cfg(h: u32, m: u32) -> Config {
        Config {
            limit_mode: LimitMode::Until,
            until_hour: h,
            until_minute: m,
            ..Config::default()
        }
    }

    #[test]
    fn until_later_today_lasts_the_difference() {
        assert_eq!(
            limit_duration(&until_cfg(18, 0), &at(16, 30)),
            Some(Duration::from_secs(90 * 60))
        );
    }

    #[test]
    fn until_a_time_already_past_means_tomorrow() {
        assert_eq!(
            limit_duration(&until_cfg(8, 0), &at(16, 0)),
            Some(Duration::from_secs(16 * 3600))
        );
        assert_eq!(
            limit_duration(&until_cfg(16, 0), &at(16, 0)),
            Some(Duration::from_secs(24 * 3600))
        );
    }

    #[test]
    fn duration_adds_hours_and_minutes() {
        let cfg = Config {
            limit_mode: LimitMode::Duration,
            limit_hours: 2,
            limit_minutes: 15,
            ..Config::default()
        };
        assert_eq!(
            limit_duration(&cfg, &at(10, 0)),
            Some(Duration::from_secs(2 * 3600 + 15 * 60))
        );
        assert_eq!(limit_duration(&Config::default(), &at(10, 0)), None);
    }
}
