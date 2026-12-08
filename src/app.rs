//! Application state, scoring session and the frame loop.
mod history_view;
mod screens;
mod tempo_learn;

use history_view::{HistSel, Metric};

use crate::analysis;
use crate::audio::{self, Engine, Song};
use crate::midi;
use crate::model::{builtin_grooves, Config, Difficulty, Groove, Instr, SongSetup};
use egui::{vec2, Color32, RichText, Ui};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

pub const ACCENT: Color32 = Color32::from_rgb(240, 140, 50);
pub const GREEN: Color32 = Color32::from_rgb(80, 200, 120);
pub const YELLOW: Color32 = Color32::from_rgb(230, 190, 60);
pub const RED: Color32 = Color32::from_rgb(230, 80, 70);
pub const FACTORY_NOTES: [u8; 6] = [60, 62, 64, 65, 67, 69];

#[derive(PartialEq, Clone, Copy)]
pub enum Tab {
    Pads,
    Grooves,
    Song,
    Play,
    History,
}

#[derive(PartialEq, Clone, Copy)]
pub enum PlayMode {
    Song,
    Dry,
}

#[derive(PartialEq, Clone, Copy)]
pub enum Run {
    Idle,
    Armed,
    Running,
    Finished,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Judge {
    Perfect,
    Good,
    Miss,
}

struct Hit {
    instr: Option<Instr>,
    note: Option<u8>,
    vel: u8,
    channel: u8,
    at: Instant,
}

pub struct Expected {
    pub t: f64,
    pub instr: Instr,
    pub step: usize,
    pub lp: usize,
    pub judge: Option<Judge>,
}

/// A groove being heard with synthesized drums.
pub(crate) struct GroovePlay {
    pub id: String,
    /// seconds per grid step
    pub step: f64,
    /// steps in one pass of the groove
    pub total: usize,
    pub loops: usize,
}

pub struct Session {
    pub groove: Groove,
    pub title: String,
    pub difficulty: Difficulty,
    pub bpm: f64,
    pub origin: f64,
    /// where the run's clock started counting (for the progress bar)
    pub start: f64,
    pub step_dur: f64,
    pub loop_len: f64,
    pub beat: f64,
    pub end_t: f64,
    pub win: (f64, f64),
    pub expected: Vec<Expected>,
    miss_ptr: usize,
    pub extras: Vec<(f64, Instr)>,
    pub points: i64,
    pub streak: u32,
    pub best_streak: u32,
    pub perfect: u32,
    pub good: u32,
    pub miss: u32,
    pub extra: u32,
    pub offsets: Vec<f64>,
    pub last_msg: Option<(Instant, String, Color32)>,
    /// next loop whose notes have not been laid out yet
    gen_lp: usize,
    /// time of the last pad hit (for the automatic stop)
    pub last_hit: f64,
    /// stop by itself after two bars without any hit
    pub auto_stop: bool,
    pub stop_reason: Option<String>,
    /// count-in bar: from `count_start` to `count_end` (equal when there is none)
    pub count_start: f64,
    pub count_end: f64,
    /// practice speed (song time runs at this rate; 1.0 = normal)
    pub speed: f64,
}

impl Session {
    pub fn new(groove: Groove, title: String, difficulty: Difficulty, bpm: f64, origin: f64, end_t: f64) -> Session {
        let beat = 60.0 / bpm;
        let bpb = groove.sig.beats() as f64;
        let step_dur = beat * bpb / groove.steps_per_bar as f64;
        let loop_len = beat * bpb * groove.bars as f64;
        let mut s = Session {
            groove,
            title,
            difficulty,
            bpm,
            origin,
            start: origin,
            step_dur,
            loop_len,
            beat,
            end_t,
            win: difficulty.windows(),
            expected: Vec::new(),
            miss_ptr: 0,
            extras: Vec::new(),
            points: 0,
            streak: 0,
            best_streak: 0,
            perfect: 0,
            good: 0,
            miss: 0,
            extra: 0,
            offsets: Vec::new(),
            last_msg: None,
            gen_lp: 0,
            last_hit: origin,
            auto_stop: false,
            stop_reason: None,
            count_start: origin,
            count_end: origin,
            speed: 1.0,
        };
        s.fill(origin + 4.0 * loop_len + 8.0);
        s
    }

    /// Lay out the notes of the following loops up to `until` (never past the end).
    fn fill(&mut self, until: f64) {
        let limit = until.min(self.end_t);
        let start = self.expected.len();
        while self.origin + self.gen_lp as f64 * self.loop_len < limit {
            let lp = self.gen_lp;
            for &(instr, step) in &self.groove.hits {
                let t = self.origin + lp as f64 * self.loop_len + step as f64 * self.step_dur;
                if t < self.end_t {
                    self.expected.push(Expected { t, instr, step, lp, judge: None });
                }
            }
            self.gen_lp += 1;
        }
        self.expected[start..].sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
    }

    pub fn bar_len(&self) -> f64 {
        self.beat * self.groove.sig.beats() as f64
    }

    /// True when the run should end by itself at time `t`.
    pub fn finished(&mut self, t: f64) -> bool {
        if t > self.end_t + self.win.1 + 0.4 {
            if self.stop_reason.is_none() {
                self.stop_reason = Some(if self.end_t.is_finite() { "Time is up.".into() } else { "Finished.".into() });
            }
            return true;
        }
        if self.auto_stop && t > self.origin && t - self.last_hit.max(self.origin) > 2.0 * self.bar_len() {
            self.stop_reason = Some("Stopped by itself: no drum hit for two bars.".into());
            return true;
        }
        false
    }

    pub fn tick(&mut self, t: f64) {
        self.fill(t + 2.0 * self.loop_len + 4.0);
        while self.miss_ptr < self.expected.len() && self.expected[self.miss_ptr].t + self.win.1 < t {
            let e = &mut self.expected[self.miss_ptr];
            if e.judge.is_none() {
                e.judge = Some(Judge::Miss);
                self.miss += 1;
                self.streak = 0;
                self.last_msg = Some((Instant::now(), format!("MISS  {}", e.instr.short()), RED));
            }
            self.miss_ptr += 1;
        }
    }

    pub fn hit(&mut self, instr: Instr, th: f64) {
        if th < self.origin - self.win.1 || th > self.end_t + self.win.1 {
            return;
        }
        self.last_hit = self.last_hit.max(th);
        let lo = self.expected.partition_point(|e| e.t < th - self.win.1);
        let mut best: Option<(usize, f64)> = None;
        for i in lo..self.expected.len() {
            let e = &self.expected[i];
            if e.t > th + self.win.1 {
                break;
            }
            if e.instr == instr && e.judge.is_none() {
                let d = th - e.t;
                if best.map(|(_, bd)| d.abs() < bd.abs()).unwrap_or(true) {
                    best = Some((i, d));
                }
            }
        }
        match best {
            Some((i, d)) => {
                let j = if d.abs() <= self.win.0 { Judge::Perfect } else { Judge::Good };
                self.expected[i].judge = Some(j);
                self.streak += 1;
                self.best_streak = self.best_streak.max(self.streak);
                self.offsets.push(d);
                let ms = (d * 1000.0).round() as i64;
                let when = if ms.abs() < 8 {
                    "on time".to_string()
                } else if ms < 0 {
                    format!("{} ms early", -ms)
                } else {
                    format!("{ms} ms late")
                };
                if j == Judge::Perfect {
                    self.perfect += 1;
                    self.points += 100;
                    self.last_msg = Some((Instant::now(), format!("PERFECT  {}  {when}", instr.short()), GREEN));
                } else {
                    self.good += 1;
                    self.points += 50;
                    self.last_msg = Some((Instant::now(), format!("GOOD  {}  {when}", instr.short()), YELLOW));
                }
            }
            None => {
                self.extra += 1;
                self.points = (self.points - 20).max(0);
                self.streak = 0;
                self.extras.push((th, instr));
                self.last_msg = Some((Instant::now(), format!("EXTRA  {} (not in the groove here)", instr.short()), RED));
            }
        }
    }

    pub fn accuracy(&self) -> f64 {
        let n = self.perfect + self.good + self.miss;
        if n == 0 {
            0.0
        } else {
            (self.perfect as f64 + 0.5 * self.good as f64) / n as f64
        }
    }

    /// Change the tempo in the middle of a run, keeping the current place in the groove.
    /// Practice speed: song time runs at `speed`, so the timing windows (real milliseconds)
    /// shrink by the same factor in song time.
    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed;
        let w = self.difficulty.windows();
        self.win = (w.0 * speed, w.1 * speed);
    }

    pub fn retempo(&mut self, t: f64, bpm: f64) {
        if (bpm - self.bpm).abs() < 1e-6 || bpm < 1.0 {
            return;
        }
        let beats_now = (t - self.origin) / self.beat;
        let origin = t - beats_now * 60.0 / bpm;
        self.realign(t, origin, bpm);
    }

    /// Put the beat grid somewhere else (new start and/or tempo) in the middle of a run.
    /// Notes already judged stay; the upcoming ones are laid out on the new grid.
    pub fn realign(&mut self, t: f64, origin: f64, bpm: f64) {
        if bpm < 1.0 || ((bpm - self.bpm).abs() < 1e-9 && (origin - self.origin).abs() < 1e-9) {
            return;
        }
        let beat = 60.0 / bpm;
        let spb = self.groove.steps_per_bar as f64;
        let bpb = self.groove.sig.beats() as f64;
        let loop_beats = bpb * self.groove.bars as f64;
        let loop_len = beat * loop_beats;
        self.expected.retain(|e| e.judge.is_some());
        let done: std::collections::HashSet<(usize, Instr, usize)> =
            self.expected.iter().map(|e| (e.lp, e.instr, e.step)).collect();
        let first_lp = if t < origin { 0 } else { ((t - origin) / loop_len).floor().max(0.0) as usize };
        let horizon = (t + 3.0 * loop_len + 8.0).min(self.end_t);
        let mut lp = first_lp;
        while origin + lp as f64 * loop_len < horizon {
            for &(instr, step) in &self.groove.hits {
                let te = origin + (lp as f64 * loop_beats + step as f64 * bpb / spb) * beat;
                if te < self.end_t && !done.contains(&(lp, instr, step)) && te + self.win.1 >= t - 1e-9 {
                    self.expected.push(Expected { t: te, instr, step, lp, judge: None });
                }
            }
            lp += 1;
        }
        self.gen_lp = lp;
        self.expected.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap());
        self.miss_ptr = 0;
        self.bpm = bpm;
        self.beat = beat;
        self.origin = origin;
        self.step_dur = beat * bpb / spb;
        self.loop_len = loop_len;
    }

    pub fn loop_index(&self, t: f64) -> usize {
        if t < self.origin {
            0
        } else {
            ((t - self.origin) / self.loop_len).floor() as usize
        }
    }
}

struct Loaded {
    file: String,
    result: Result<(Song, analysis::TempoResult, Vec<f32>), String>,
}

pub struct App {
    cfg: Config,
    dirty: bool,
    tab: Tab,
    engine: Engine,
    midi: midi::MidiIn,
    midi_ports: Vec<String>,
    learn: Option<Instr>,
    note_flash: HashMap<u8, Instant>,
    instr_flash: HashMap<Instr, Instant>,
    midi_log: VecDeque<String>,
    sel_groove: String,
    music_files: Vec<String>,
    song_file: Option<String>,
    song: Option<Arc<Song>>,
    peaks: Vec<f32>,
    detected: Option<analysis::TempoResult>,
    loading: Option<Receiver<Loaded>>,
    song_error: Option<String>,
    preview: bool,
    preview_pos: f64,
    taps: Vec<f64>,
    mode: PlayMode,
    difficulty: Difficulty,
    song_on: bool,
    click_on: bool,
    run: Run,
    session: Option<Session>,
    history: crate::history::History,
    hist_month: chrono::NaiveDate,
    hist_sel: HistSel,
    hist_metric: Metric,
    /// start position the beat-shift slider is centred on
    shift_anchor: Option<f32>,
    groove_msg: Option<String>,
    /// the groove being heard on the Grooves screen (synthesized drums)
    pub(crate) groove_play: Option<GroovePlay>,
    /// tempo for hearing a groove
    pub(crate) listen_bpm: f32,
    learn_tempo: tempo_learn::TempoLearn,
    learn_open: bool,
    play_msg: Option<String>,
    screenshot: Option<PathBuf>,
    frame: u64,
    shot_sent: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, screenshot: Option<PathBuf>) -> App {
        let mut visuals = egui::Visuals::dark();
        visuals.selection.bg_fill = Color32::from_rgb(170, 90, 30);
        visuals.panel_fill = Color32::from_rgb(28, 30, 36);
        cc.egui_ctx.set_visuals(visuals);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.spacing.item_spacing = vec2(8.0, 6.0);
        style.spacing.button_padding = vec2(10.0, 5.0);
        cc.egui_ctx.set_style(style);

        let quiet = screenshot.is_some();
        let cfg = if quiet { Config::default() } else { Config::load() };
        let engine = Engine::new(!quiet);
        let mut app = App {
            cfg,
            dirty: false,
            tab: if quiet { Tab::Play } else { Tab::Pads },
            engine,
            midi: midi::MidiIn::new(),
            midi_ports: Vec::new(),
            learn: None,
            note_flash: HashMap::new(),
            instr_flash: HashMap::new(),
            midi_log: VecDeque::new(),
            sel_groove: "ex1".into(),
            music_files: Vec::new(),
            song_file: None,
            song: None,
            peaks: Vec::new(),
            detected: None,
            loading: None,
            song_error: None,
            preview: false,
            preview_pos: 0.0,
            taps: Vec::new(),
            mode: PlayMode::Song,
            difficulty: Difficulty::Easy,
            song_on: true,
            click_on: true,
            run: Run::Idle,
            session: None,
            history: if quiet { crate::history::sample() } else { crate::history::History::load() },
            hist_month: history_view::first_of_month(chrono::Local::now().date_naive()),
            hist_sel: HistSel::Day(chrono::Local::now().date_naive()),
            hist_metric: Metric::Points,
            shift_anchor: None,
            groove_msg: None,
            groove_play: None,
            listen_bpm: 0.0,
            learn_tempo: Default::default(),
            learn_open: false,
            play_msg: None,
            screenshot,
            frame: 0,
            shot_sent: false,
        };
        if quiet {
            app.tab = match std::env::var("NORDDRUM_TAB").as_deref() {
                Ok("pads") => Tab::Pads,
                Ok("grooves") => Tab::Grooves,
                Ok("song") => Tab::Song,
                Ok("history") => Tab::History,
                _ => Tab::Play,
            };
            if let Ok(g) = std::env::var("NORDDRUM_GROOVE") {
                app.sel_groove = g;
            }
            if std::env::var("NORDDRUM_LISTEN").is_ok() {
                if let Some(g) = app.groove_by_id(&app.sel_groove.clone()) {
                    app.listen_bpm = 100.0;
                    app.play_groove_sound(&g, 100.0);
                }
            }
            let today = chrono::Local::now().date_naive();
            match std::env::var("NORDDRUM_HIST").as_deref() {
                Ok("week") => app.hist_sel = HistSel::Week(today - chrono::Days::new(chrono::Datelike::weekday(&today).num_days_from_monday() as u64)),
                Ok("month") => app.hist_sel = HistSel::Month(history_view::first_of_month(today)),
                _ => {}
            }
        }
        app.scan_music();
        if !quiet {
            app.refresh_ports(true);
        }
        if let Some(f) = app.cfg.last_song.clone() {
            if app.music_files.contains(&f) {
                app.load_song(f);
            }
        }
        app
    }

    /// All grooves, sorted by group (built-in groups first).
    fn all_grooves(&self) -> Vec<Groove> {
        let mut v = builtin_grooves();
        v.extend(self.cfg.grooves.iter().cloned());
        let order = crate::model::group_order(&v);
        v.sort_by_key(|g| order.iter().position(|n| n == g.group_name()).unwrap_or(usize::MAX));
        v
    }

    /// (id, name, group) for the groove pickers.
    fn groove_list(&self) -> Vec<(String, String, String)> {
        self.all_grooves().into_iter().map(|g| (g.id.clone(), g.name.clone(), g.group_name().to_string())).collect()
    }

    /// Songs (and level) a groove is tied to.
    fn songs_for_groove(&self, id: &str) -> Vec<(String, Difficulty)> {
        let mut v = Vec::new();
        for s in &self.cfg.songs {
            for d in Difficulty::ALL {
                if s.slot(d).as_deref() == Some(id) {
                    v.push((s.file.clone(), d));
                }
            }
        }
        v
    }

    /// Pick the groove to play. A groove tied to another song switches to that song;
    /// an untied groove is tied to the current song at the current level.
    fn choose_play_groove(&mut self, id: String) {
        self.play_msg = None;
        if let Some(f) = self.song_file.clone() {
            if let Some(s) = self.cfg.song(&f) {
                if let Some(d) = Difficulty::ALL.iter().find(|d| s.slot(**d).as_deref() == Some(id.as_str())) {
                    self.difficulty = *d;
                    return;
                }
            }
        }
        if self.follow_groove_song(&id) {
            return;
        }
        if let Some(f) = self.song_file.clone() {
            if let Some(s) = self.cfg.song_mut(&f) {
                *s.slot_mut(self.difficulty) = Some(id);
                self.dirty = true;
            }
        }
    }

    /// If the groove is tied to another song, switch to that song (and its level).
    fn follow_groove_song(&mut self, id: &str) -> bool {
        if let Some(f) = self.song_file.clone() {
            if let Some(s) = self.cfg.song(&f) {
                if let Some(d) = Difficulty::ALL.iter().find(|d| s.slot(**d).as_deref() == Some(id)) {
                    self.difficulty = *d;
                    return false;
                }
            }
        }
        if self.run == Run::Running || self.learn_tempo.running {
            return false;
        }
        if let Some((file, d)) = self.songs_for_groove(id).into_iter().find(|(f, _)| self.music_files.contains(f)) {
            self.difficulty = d;
            let msg = format!("Switched to the song \"{}\" ({}) - this groove is tied to it.", song_title(&file), d.name());
            self.play_msg = Some(msg.clone());
            self.groove_msg = Some(msg);
            self.load_song(file);
            self.sel_groove = id.to_string();
            return true;
        }
        false
    }

    /// Select the groove that belongs to the current song (current level first).
    fn sync_groove_to_song(&mut self) {
        let Some(s) = self.setup() else { return };
        let id = s.slot(self.difficulty).clone().or_else(|| Difficulty::ALL.iter().find_map(|d| s.slot(*d).clone()));
        if let Some(id) = id {
            if let Some(d) = Difficulty::ALL.iter().find(|d| s.slot(**d).as_deref() == Some(id.as_str())) {
                self.difficulty = *d;
            }
            self.sel_groove = id;
        }
    }

    /// Save grooves (one, or a whole group) to a file the person chooses.
    fn save_grooves(&mut self, grooves: Vec<Groove>, group: Option<String>, file_name: &str) {
        let safe: String = file_name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let Some(path) = rfd::FileDialog::new()
            .set_file_name(format!("{}.groove.json", safe.trim()))
            .add_filter("Groove file", &["json"])
            .save_file()
        else {
            return;
        };
        let n = grooves.len();
        let file = crate::model::GrooveFile {
            app: "NordDrum Trainer".into(),
            group,
            grooves: grooves.into_iter().map(|mut g| { g.builtin = false; g }).collect(),
        };
        self.groove_msg = Some(match serde_json::to_string_pretty(&file).map_err(|e| e.to_string()).and_then(|t| std::fs::write(&path, t).map_err(|e| e.to_string())) {
            Ok(()) => format!("Saved {n} groove(s)."),
            Err(e) => format!("Could not save: {e}"),
        });
    }

    /// Load one groove or a group from a file.
    fn load_grooves(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Groove file", &["json"]).pick_file() else { return };
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                self.groove_msg = Some(format!("Could not read the file: {e}"));
                return;
            }
        };
        let grooves: Vec<Groove> = if let Ok(f) = serde_json::from_str::<crate::model::GrooveFile>(&text) {
            f.grooves
        } else if let Ok(g) = serde_json::from_str::<Groove>(&text) {
            vec![g]
        } else {
            self.groove_msg = Some("This file is not a groove file.".into());
            return;
        };
        let (added, skipped, first) = self.import_grooves(grooves);
        if let Some(id) = first {
            self.sel_groove = id;
        }
        self.groove_msg = Some(if skipped > 0 {
            format!("Loaded {added} groove(s); {skipped} were already there.")
        } else {
            format!("Loaded {added} groove(s).")
        });
    }

    /// Add grooves as the person's own. Exact copies of existing grooves are skipped.
    fn import_grooves(&mut self, grooves: Vec<Groove>) -> (usize, usize, Option<String>) {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let (mut added, mut skipped, mut first) = (0, 0, None);
        for (i, mut g) in grooves.into_iter().enumerate() {
            g.builtin = false;
            if g.steps_per_bar == 0 || g.bars == 0 {
                continue;
            }
            let all = self.all_grooves();
            if all.iter().any(|x| x.hits == g.hits && x.steps_per_bar == g.steps_per_bar && x.bars == g.bars && x.name == g.name && x.group_name() == g.group_name()) {
                skipped += 1;
                continue;
            }
            if g.id.is_empty() || all.iter().any(|x| x.id == g.id) {
                g.id = format!("g{stamp}_{i}");
            }
            first.get_or_insert(g.id.clone());
            self.cfg.grooves.push(g);
            added += 1;
        }
        if added > 0 {
            self.dirty = true;
        }
        (added, skipped, first)
    }

    fn groove_by_id(&self, id: &str) -> Option<Groove> {
        self.all_grooves().into_iter().find(|g| g.id == id)
    }

    fn setup(&self) -> Option<&SongSetup> {
        self.song_file.as_ref().and_then(|f| self.cfg.song(f))
    }

    fn play_groove(&self) -> Groove {
        let id = match self.mode {
            PlayMode::Song => self
                .setup()
                .and_then(|s| s.slot(self.difficulty).clone().or_else(|| s.easy.clone()))
                .or_else(|| Some("ex1".into())),
            PlayMode::Dry => self.cfg.dry_groove.clone(),
        };
        id.and_then(|id| self.groove_by_id(&id))
            .unwrap_or_else(|| builtin_grooves()[0].clone())
    }

    fn refresh_ports(&mut self, auto: bool) {
        self.midi_ports = midi::list_ports();
        if auto && !self.midi.connected() {
            let pick = self
                .cfg
                .midi_port
                .clone()
                .filter(|p| self.midi_ports.contains(p))
                .or_else(|| self.midi_ports.iter().find(|p| p.contains("UM-ONE")).cloned())
                .or_else(|| self.midi_ports.first().cloned());
            if let Some(p) = pick {
                self.midi.connect(&p);
            }
        }
    }

    fn scan_music(&mut self) {
        let mut files: Vec<String> = std::fs::read_dir(&self.cfg.music_dir)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter(|n| {
                        let l = n.to_lowercase();
                        (l.ends_with(".mp3") || l.ends_with(".wav")) && !n.starts_with('.')
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by_key(|a| a.to_lowercase());
        self.music_files = files;
    }

    fn load_song(&mut self, file: String) {
        self.stop_preview();
        self.song = None;
        self.peaks.clear();
        self.detected = None;
        self.shift_anchor = None;
        self.song_error = None;
        self.preview_pos = 0.0;
        self.engine.set_song(None);
        self.song_file = Some(file.clone());
        self.sync_groove_to_song();
        if self.cfg.last_song.as_ref() != Some(&file) {
            self.cfg.last_song = Some(file.clone());
            self.dirty = true;
        }
        let path = Path::new(&self.cfg.music_dir).join(&file);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = audio::decode(&path).map(|song| {
                let tempo = analysis::detect(&song);
                let peaks = song.peaks(1200);
                (song, tempo, peaks)
            });
            let _ = tx.send(Loaded { file, result });
        });
        self.loading = Some(rx);
    }

    fn poll_loading(&mut self) {
        let Some(rx) = &self.loading else { return };
        let Ok(l) = rx.try_recv() else { return };
        self.loading = None;
        if Some(&l.file) != self.song_file.as_ref() {
            return;
        }
        match l.result {
            Ok((song, tempo, peaks)) => {
                let song = Arc::new(song);
                self.engine.set_song(Some(song.clone()));
                self.song = Some(song);
                self.peaks = peaks;
                if self.cfg.song(&l.file).is_none() {
                    self.cfg.songs.push(SongSetup {
                        file: l.file.clone(),
                        bpm: tempo.bpm,
                        sig: Default::default(),
                        offset: tempo.first_beat,
                        easy: None,
                        medium: None,
                        hard: None,
                        speed: 1.0,
                    });
                    self.dirty = true;
                }
                self.detected = Some(tempo);
            }
            Err(e) => self.song_error = Some(e),
        }
    }

    fn stop_preview(&mut self) {
        if self.preview {
            self.preview_pos = self.engine.time().max(0.0);
            self.engine.stop();
            self.preview = false;
        }
    }

    fn collect_hits(&mut self, ctx: &egui::Context) -> Vec<Hit> {
        let mut hits: Vec<Hit> = self
            .midi
            .rx
            .try_iter()
            .map(|e| Hit { instr: None, note: Some(e.note), vel: e.vel, channel: e.channel, at: e.at })
            .collect();
        for h in hits.iter_mut() {
            h.instr = h.note.and_then(|n| self.cfg.instr_for_note(n));
        }
        if !ctx.wants_keyboard_input() {
            let now = Instant::now();
            ctx.input(|i| {
                for ins in Instr::ALL {
                    if ins.keys().iter().any(|k| i.key_pressed(*k)) {
                        hits.push(Hit { instr: Some(ins), note: None, vel: 100, channel: 0, at: now });
                    }
                }
            });
        }
        hits
    }

    fn handle_hits(&mut self, hits: Vec<Hit>) {
        for h in hits {
            if let Some(n) = h.note {
                self.note_flash.insert(n, h.at);
                let name = h.instr.map(|i| i.short().to_string()).unwrap_or_else(|| "not assigned".into());
                self.midi_log.push_front(format!(
                    "ch {:>2}   note {:>3} ({:<3})   vel {:>3}   ->  {}",
                    h.channel,
                    n,
                    note_name(n),
                    h.vel,
                    name
                ));
                self.midi_log.truncate(12);
                if let Some(ins) = self.learn.take() {
                    self.cfg.assign(ins, n);
                    self.dirty = true;
                    self.instr_flash.insert(ins, h.at);
                    continue;
                }
            }
            if self.learn_tempo.running {
                let t = self.engine.time_at(h.at) - self.cfg.latency_ms as f64 / 1000.0;
                let key = match (h.note, h.instr) {
                    (Some(n), _) => n as u16,
                    (None, Some(i)) => 1000 + Instr::ALL.iter().position(|x| *x == i).unwrap_or(0) as u16,
                    _ => 999,
                };
                self.learn_tempo.taps.push((t, key));
                if let Some(i) = h.instr {
                    self.instr_flash.insert(i, h.at);
                }
                continue;
            }
            let Some(ins) = h.instr else { continue };
            self.instr_flash.insert(ins, h.at);
            match self.run {
                Run::Armed => self.start_run(),
                Run::Running => {
                    let speed = self.session.as_ref().map(|s| s.speed).unwrap_or(1.0);
                    let th = self.engine.time_at(h.at) - self.cfg.latency_ms as f64 / 1000.0 * speed;
                    if let Some(s) = self.session.as_mut() {
                        s.hit(ins, th);
                    }
                }
                _ => {
                    if self.tab == Tab::Song {
                        let t = if self.preview { self.engine.time_at(h.at) } else { secs_since_start(h.at) };
                        self.add_tap(t);
                    }
                }
            }
        }
    }

    fn add_tap(&mut self, t: f64) {
        if let Some(&last) = self.taps.last() {
            if t - last > 2.0 || t < last {
                self.taps.clear();
            }
        }
        self.taps.push(t);
        if self.taps.len() > 16 {
            self.taps.remove(0);
        }
    }

    fn tap_bpm(&self) -> Option<f64> {
        if self.taps.len() < 4 {
            return None;
        }
        let n = self.taps.len() - 1;
        let span = self.taps[n] - self.taps[0];
        if span <= 0.0 {
            return None;
        }
        Some(60.0 * n as f64 / span)
    }

    /// Practice speed for the current run: the song's slow-down in song mode, else normal.
    pub(crate) fn play_speed(&self) -> f64 {
        match self.mode {
            PlayMode::Song => self.setup().map(|s| s.speed as f64).unwrap_or(1.0).clamp(0.25, 2.0),
            PlayMode::Dry => 1.0,
        }
    }

    /// Synthesize `g` with drum sounds and play it four times.
    pub(crate) fn play_groove_sound(&mut self, g: &Groove, bpm: f64) {
        const LOOPS: usize = 4;
        let clip = crate::drums::render(g, bpm, LOOPS, self.engine.rate);
        self.engine.play_clip(Arc::new(clip));
        self.groove_play = Some(GroovePlay {
            id: g.id.clone(),
            step: crate::drums::step_secs(g, bpm),
            total: g.steps_per_bar * g.bars,
            loops: LOOPS,
        });
    }

    pub(crate) fn stop_groove_sound(&mut self) {
        self.engine.stop_clip();
        self.groove_play = None;
    }

    /// (position in steps within the groove, loop number) of the groove being heard.
    pub(crate) fn groove_play_pos(&mut self) -> Option<(f64, usize)> {
        let gp = self.groove_play.as_ref()?;
        let Some(t) = self.engine.clip_time() else {
            self.groove_play = None;
            return None;
        };
        let steps = t / gp.step;
        let lp = (steps / gp.total as f64).floor() as usize;
        if lp >= gp.loops {
            return None;
        }
        Some((steps - (lp * gp.total) as f64, lp))
    }

    fn start_run(&mut self) {
        let groove = self.play_groove();
        let (bpm, origin, t0, end_t, title) = match self.mode {
            PlayMode::Song => {
                let Some(setup) = self.setup().cloned() else { return };
                let Some(song) = self.song.clone() else { return };
                let end = match self.cfg.run_secs {
                    Some(secs) => (setup.offset as f64 + secs as f64 * self.play_speed()).min(song.duration()),
                    None => song.duration(),
                };
                (setup.bpm as f64, setup.offset as f64, 0.0, end, song_title(&setup.file))
            }
            PlayMode::Dry => {
                let bpm = self.cfg.dry_bpm as f64;
                let end = self.cfg.run_secs.map(|s| s as f64).unwrap_or(f64::INFINITY);
                (bpm, 0.0, 0.0, end, "Dry practice (metronome only)".to_string())
            }
        };
        let bpb = match self.mode {
            PlayMode::Song => self.setup().map(|s| s.sig.beats()).unwrap_or(4),
            PlayMode::Dry => groove.sig.beats(),
        };
        // one bar of count-in (as many clicks as the bar has beats), ending on the first bar line
        // of the song's grid at or after the song start, so the count starts on an accented "1"
        let bar = 60.0 / bpm * bpb as f64;
        let first = origin - (origin / bar).floor() * bar;
        let beat = 60.0 / bpm;
        let (t0, count_end) = if self.cfg.count_in { (first - bpb as f64 * beat, first) } else { (t0, t0) };
        let song_on = self.mode == PlayMode::Song && self.song_on;
        let click = self.click_on || self.cfg.count_in;
        self.engine.update_live(bpm, origin, song_on, click, self.cfg.song_volume, self.cfg.click_volume);
        self.engine.set_beats_per_bar(bpb);
        self.engine.start(t0, bpm, origin, song_on, click);
        let speed = self.play_speed();
        self.engine.set_speed(speed);
        let mut session = Session::new(groove, title, self.difficulty, bpm, origin, end_t);
        session.set_speed(speed);
        session.count_start = t0;
        session.count_end = count_end;
        session.auto_stop = self.mode == PlayMode::Dry && self.cfg.run_secs.is_none();
        self.session = Some(session);
        self.run = Run::Running;
    }

    fn stop_run(&mut self) {
        let t = self.engine.time();
        self.engine.stop();
        self.record_session(t);
        if let Some(s) = self.session.as_mut() {
            if s.stop_reason.is_none() {
                s.stop_reason = Some("Stopped by you.".into());
            }
        }
        self.run = if self.session.is_some() { Run::Finished } else { Run::Idle };
    }

    /// Save the finished run to the practice history.
    fn record_session(&mut self, t: f64) {
        let Some(s) = &self.session else { return };
        if self.run != Run::Running || s.perfect + s.good + s.miss == 0 {
            return;
        }
        let played = (t.min(s.end_t) - s.start).max(0.0);
        self.history.records.push(crate::history::Record {
            when: chrono::Local::now().timestamp(),
            title: s.title.clone(),
            groove: s.groove.name.clone(),
            mode: match self.mode {
                PlayMode::Song => "Song".into(),
                PlayMode::Dry => "Dry".into(),
            },
            level: s.difficulty.name().into(),
            bpm: (s.bpm * s.speed) as f32,
            secs: (played / s.speed) as f32,
            points: s.points,
            accuracy: s.accuracy() as f32,
            perfect: s.perfect,
            good: s.good,
            miss: s.miss,
            extra: s.extra,
            best_streak: s.best_streak,
        });
        if self.screenshot.is_none() {
            self.history.save();
        }
    }

    fn arm(&mut self) {
        self.stop_preview();
        self.session = None;
        self.run = Run::Armed;
    }
}

pub fn secs_since_start(at: Instant) -> f64 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    let s = *START.get_or_init(Instant::now);
    if at >= s {
        (at - s).as_secs_f64()
    } else {
        0.0
    }
}

pub fn note_name(n: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(n % 12) as usize], (n / 12) as i32 - 1)
}

pub fn song_title(file: &str) -> String {
    file.rsplit_once('.').map(|(a, _)| a.to_string()).unwrap_or_else(|| file.to_string())
}

pub fn fmt_time(s: f64) -> String {
    let neg = s < 0.0;
    let s = s.abs();
    let m = (s / 60.0).floor();
    format!("{}{}:{:04.1}", if neg { "-" } else { "" }, m as i64, s - m * 60.0)
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(Color32::from_rgb(38, 41, 49))
        .corner_radius(8.0)
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn title(ui: &mut Ui, t: &str) {
    ui.label(RichText::new(t).size(17.0).strong().color(Color32::from_gray(235)));
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame += 1;
        ctx.request_repaint();
        self.engine.tick_without_device();
        self.poll_loading();

        let hits = self.collect_hits(ctx);
        self.handle_hits(hits);

        self.learn_tick();
        if self.run == Run::Running {
            let t = self.engine.time();
            let mut done = false;
            if let Some(s) = self.session.as_mut() {
                s.tick(t);
                if s.finished(t) {
                    done = true;
                }
            }
            let speed = self.play_speed();
            self.engine.set_speed(speed);
            if let Some(s) = self.session.as_mut() {
                s.set_speed(speed);
            }
            let (bpm, origin, count_end) = self.session.as_ref().map(|s| (s.bpm, s.origin, s.count_end)).unwrap_or((100.0, 0.0, 0.0));
            let song_on = self.mode == PlayMode::Song && self.song_on;
            // the count-in always clicks, even when the click is switched off
            let click = self.click_on || t < count_end - 0.01;
            self.engine.update_live(bpm, origin, song_on, click, self.cfg.song_volume, self.cfg.click_volume);
            if done {
                self.stop_run();
            }
        } else if self.preview {
            if let Some(s) = self.setup() {
                let (b, o) = (s.bpm as f64, s.offset as f64);
                self.engine.update_live(b, o, true, self.click_on, self.cfg.song_volume, self.cfg.click_volume);
            }
            if let Some(song) = &self.song {
                if self.engine.time() > song.duration() {
                    self.stop_preview();
                    self.preview_pos = 0.0;
                }
            }
        }

        egui::TopBottomPanel::top("top")
            .frame(egui::Frame::new().fill(Color32::from_rgb(20, 22, 27)).inner_margin(egui::Margin::symmetric(14, 10)))
            .show(ctx, |ui| self.top_bar(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(Color32::from_rgb(28, 30, 36)).inner_margin(16.0))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.tab {
                    Tab::Pads => self.ui_pads(ui),
                    Tab::Grooves => self.ui_grooves(ui),
                    Tab::Song => self.ui_song(ui),
                    Tab::Play => self.ui_play(ui),
                    Tab::History => self.ui_history(ui),
                });
            });

        if self.dirty && self.screenshot.is_none() {
            self.cfg.save();
            self.dirty = false;
        }

        if let Some(path) = self.screenshot.clone() {
            if std::env::var("NORDDRUM_LEARN").is_ok() && self.learn_tempo.result.is_none() && self.learn_tempo.msg.is_none() {
                if let Some(setup) = self.setup().cloned() {
                    // simulated hits: a shaky start, then steady, slightly slower than the saved tempo
                    let p = 60.0 / (setup.bpm as f64 - 0.4);
                    // two pads: bass drum (note 60) on beat 1, snare (62) on the other beats; bar 1 one beat later
                    self.learn_tempo.taps = (0..56)
                        .map(|k| {
                            let t = setup.offset as f64 + 0.012 + k as f64 * p + if k < 12 { 0.05 * ((k % 3) as f64 - 1.0) } else { 0.01 * ((k * 7 % 5) as f64 - 2.0) / 2.0 };
                            (t, if k % 4 == 1 { 60u16 } else { 62u16 })
                        })
                        .collect();
                    self.learn_finish();
                    self.learn_open = true;
                }
            }
            let demo = std::env::var("NORDDRUM_DEMO").is_ok();
            if demo {
                if self.frame == 5 {
                    self.mode = PlayMode::Dry;
                    self.start_run();
                }
                let t = self.engine.time();
                if let Some(s) = self.session.as_mut() {
                    let due: Vec<(usize, Instr, f64)> = s
                        .expected
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.judge.is_none() && e.t <= t)
                        .map(|(i, e)| (i, e.instr, e.t))
                        .collect();
                    for (i, ins, et) in due {
                        if i % 7 != 3 {
                            let off = if i % 3 == 0 { 0.07 } else { 0.01 };
                            s.hit(ins, et + off);
                        }
                    }
                }
            }
            let waited = self.loading.is_none() || self.frame > 3000;
            let demo_ok = !demo || self.engine.time() > 3.9 || self.run == Run::Finished;
            if self.frame >= 120 && waited && demo_ok && !self.shot_sent {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                self.shot_sent = true;
            }
            let img = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| {
                    if let egui::Event::Screenshot { image, .. } = e {
                        Some(image.clone())
                    } else {
                        None
                    }
                })
            });
            if let Some(img) = img {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    buf.extend_from_slice(&p.to_srgba_unmultiplied());
                }
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                if let Some(im) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                    if let Err(e) = im.save(&path) {
                        eprintln!("screenshot failed: {e}");
                    }
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoring_judges_hits() {
        let g = builtin_grooves()[0].clone();
        // 120 BPM: eighth = 0.25 s, bar = 2 s, origin 1 s, two bars
        let mut s = Session::new(g, "t".into(), Difficulty::Easy, 120.0, 1.0, 5.0);
        assert_eq!(s.expected.len(), 2 * 13);
        s.hit(Instr::Bass, 1.01); // perfect
        s.hit(Instr::HiHat, 1.08); // good (80 ms)
        s.hit(Instr::Snare, 1.0); // extra: snare is on beat 2
        s.hit(Instr::Snare, 1.5 - 0.03); // perfect, early
        assert_eq!((s.perfect, s.good, s.extra), (2, 1, 1));
        s.tick(5.5);
        assert_eq!(s.miss as usize, 26 - 3);
        assert!(s.accuracy() > 0.0 && s.accuracy() < 0.2);
    }

    #[test]
    fn retempo_keeps_place() {
        let g = builtin_grooves()[0].clone();
        let mut s = Session::new(g, "t".into(), Difficulty::Easy, 120.0, 0.0, 60.0);
        s.hit(Instr::Bass, 0.0);
        // at t = 1.0 we are on beat 3 of bar 1; slow down to 60 BPM
        s.retempo(1.0, 60.0);
        assert!((s.origin - (-1.0)).abs() < 1e-9);
        // bass on "3" (step 4) must still be at t = 1.0, the next one ("3+") half a beat later at 60 BPM
        assert!(s.expected.iter().any(|e| e.instr == Instr::Bass && e.lp == 0 && e.step == 5 && (e.t - 1.5).abs() < 1e-9));
        assert_eq!(s.perfect, 1);
        assert!(s.expected.iter().all(|e| e.t < 60.0));
    }

    #[test]
    fn endless_run_fills_and_auto_stops() {
        let g = builtin_grooves()[0].clone();
        // 120 BPM, bar = 2 s, endless
        let mut s = Session::new(g, "t".into(), Difficulty::Easy, 120.0, 0.0, f64::INFINITY);
        s.auto_stop = true;
        s.hit(Instr::Bass, 0.0);
        s.tick(30.0);
        assert!(s.expected.iter().any(|e| e.t > 30.0));
        assert!(s.expected.windows(2).all(|w| w[0].t <= w[1].t));
        assert!(!s.finished(3.9));
        assert!(s.finished(4.1));
        assert!(s.stop_reason.is_some());
    }

    #[test]
    fn timed_run_ends() {
        let g = builtin_grooves()[0].clone();
        let mut s = Session::new(g, "t".into(), Difficulty::Easy, 120.0, 0.0, 15.0);
        s.tick(100.0);
        assert!(s.expected.iter().all(|e| e.t < 15.0));
        assert!(!s.finished(14.0));
        assert!(s.finished(15.6));
    }

    #[test]
    fn realign_moves_upcoming_notes() {
        let g = builtin_grooves()[0].clone();
        let mut s = Session::new(g, "t".into(), Difficulty::Easy, 120.0, 1.0, 60.0);
        s.hit(Instr::Bass, 1.0);
        s.realign(1.2, 1.03, 120.0);
        assert_eq!(s.perfect, 1);
        // the hi-hat on "1+" (step 1) now sits 30 ms later
        assert!(s.expected.iter().any(|e| e.instr == Instr::HiHat && e.step == 1 && e.lp == 0 && (e.t - 1.28).abs() < 1e-9));
        assert!(s.expected.windows(2).all(|w| w[0].t <= w[1].t));
    }

    #[test]
    fn sheet_grooves_and_groups() {
        let g = builtin_grooves();
        assert_eq!(g.len(), 38);
        let cf: Vec<&Groove> = g.iter().filter(|x| x.group == crate::model::GROUP_COMBO).collect();
        assert_eq!(cf.len(), 7);
        assert!(cf.iter().all(|x| x.bars == 2 && x.has(Instr::Bass, 4) && x.has(Instr::Snare, 6) && x.has(Instr::HiHat, 7)));
        // Ex 4, bar 2: high tom on 1, mid tom on 2 and 2+, snare + floor tom on 3 and 4
        let ex4 = cf.iter().find(|x| x.id == "cf4").unwrap();
        assert!(ex4.has(Instr::Tom1, 8) && ex4.has(Instr::Tom2, 11) && ex4.has(Instr::Snare, 14) && ex4.has(Instr::Tom3, 14) && !ex4.has(Instr::HiHat, 8));
        // Ex 6, bar 2: groove for half a bar, snare on 3, rest on 4
        let ex6 = cf.iter().find(|x| x.id == "cf6").unwrap();
        assert!(ex6.has(Instr::Bass, 8) && ex6.has(Instr::Snare, 10) && ex6.has(Instr::Snare, 12) && !ex6.hits.iter().any(|h| h.1 > 12));
        let ks: Vec<&Groove> = g.iter().filter(|x| x.group == crate::model::GROUP_KICKSNARE).collect();
        assert_eq!(ks.len(), 4);
        // Ex 14: snare on 1, 2+ and 4; bass on 1+, 2, 3, 3+ and 4+
        let ex14 = ks.iter().find(|x| x.id == "ks14").unwrap();
        assert!(ex14.has(Instr::Snare, 0) && !ex14.has(Instr::Bass, 0) && ex14.has(Instr::Bass, 7) && ex14.hits.len() == 8 + 3 + 5);
        let sv2: Vec<&Groove> = g.iter().filter(|x| x.group == crate::model::GROUP_SNARE2).collect();
        assert_eq!(sv2.len(), 5);
        assert!(sv2.iter().all(|x| x.bars == 2 && x.has(Instr::Bass, 12) && x.has(Instr::Snare, 10) && x.has(Instr::HiHat, 15)));
        // Ex 12, bar 1: snare on 1+, 2+ and 4
        let ex12 = sv2.iter().find(|x| x.id == "sv12").unwrap();
        assert!(ex12.has(Instr::Snare, 1) && ex12.has(Instr::Snare, 3) && !ex12.has(Instr::Snare, 2) && !ex12.has(Instr::Snare, 13));
        let sv: Vec<&Groove> = g.iter().filter(|x| x.group == crate::model::GROUP_SNARE).collect();
        assert_eq!(sv.len(), 7);
        assert!(sv.iter().all(|x| x.bars == 1 && x.has(Instr::Bass, 0) && x.has(Instr::Bass, 4) && !x.has(Instr::Bass, 2)));
        // Ex 7 (page 3): snare on 1+, 2+ and 4
        let ex7 = sv.iter().find(|x| x.id == "sv7").unwrap();
        assert!(ex7.has(Instr::Snare, 1) && ex7.has(Instr::Snare, 3) && ex7.has(Instr::Snare, 6) && !ex7.has(Instr::Snare, 2));
        assert_eq!(g.iter().filter(|x| x.group == crate::model::GROUP_1BAR).count(), 6);
        assert!(g.iter().filter(|x| x.group == crate::model::GROUP_2BAR).all(|x| x.bars == 2 && x.has(Instr::Snare, 14)));
        // Ex 10, bar 2: bass on 1, 3+ and 4+
        let ex10 = g.iter().find(|x| x.id == "ex10").unwrap();
        assert!(ex10.has(Instr::Bass, 8) && ex10.has(Instr::Bass, 13) && ex10.has(Instr::Bass, 15) && !ex10.has(Instr::Bass, 12));
        // save/load format round trip
        let file = crate::model::GrooveFile { app: "x".into(), group: Some("G".into()), grooves: g.clone() };
        let back: crate::model::GrooveFile = serde_json::from_str(&serde_json::to_string(&file).unwrap()).unwrap();
        assert_eq!(back.grooves, g);
    }

    #[test]
    fn first_fills_and_hands() {
        let all = builtin_grooves();
        let ff: Vec<&Groove> = all.iter().filter(|g| g.group == crate::model::GROUP_FILLS).collect();
        assert_eq!(ff.len(), 5);
        let ex4 = ff.iter().find(|g| g.id == "ff4").unwrap();
        assert!(ex4.has(Instr::Tom1, 10) && ex4.has(Instr::Tom2, 12) && ex4.has(Instr::Tom3, 15));
        assert_eq!(ex4.hand(8), Some('R'));
        assert_eq!(ex4.hand(9), Some('L'));
        let ex3 = ff.iter().find(|g| g.id == "ff3").unwrap();
        assert!(ex3.has(Instr::Crash, 0) && !ex3.has(Instr::HiHat, 0));
        // hands move with the notes when the grid changes
        let mut g = (*ex4).clone();
        g.set_grid_note(16);
        assert_eq!(g.hand(18), Some('L'));
        g.cycle_hand(18);
        assert_eq!(g.hand(18), None);
        g.cycle_hand(18);
        assert_eq!(g.hand(18), Some('R'));
    }

    #[test]
    fn time_signature() {
        use crate::model::TimeSig;
        let mut g = builtin_grooves()[0].clone();
        g.set_sig(TimeSig { num: 3, den: 4 });
        assert_eq!(g.steps_per_bar, 6);
        assert!(g.has(Instr::Bass, 4) && g.has(Instr::Bass, 5) && !g.hits.iter().any(|h| h.1 >= 6));
        assert_eq!(g.count_label(2), "2");
        // 3/4 at 120 BPM: bar = 1.5 s
        let s = Session::new(g.clone(), "t".into(), Difficulty::Easy, 120.0, 0.0, 3.0);
        assert!((s.loop_len - 1.5).abs() < 1e-9);
        g.set_sig(TimeSig { num: 6, den: 8 });
        assert_eq!(g.steps_per_bar, 6);
        assert_eq!(g.grid_note(), 8);
        g.set_grid_note(16);
        assert_eq!(g.steps_per_bar, 12);
    }

    #[test]
    fn groove_resolution_change() {
        let mut g = builtin_grooves()[0].clone();
        g.set_grid_note(16);
        assert!(g.has(Instr::Bass, 10) && g.has(Instr::Snare, 4));
        g.set_grid_note(8);
        assert_eq!(g, builtin_grooves()[0].clone());
        g.set_bars(2);
        assert!(g.has(Instr::Bass, 8 + 5));
    }
}
