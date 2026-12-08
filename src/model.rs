use egui::{Color32, Key};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug, PartialOrd, Ord)]
pub enum Instr {
    Crash,
    HiHat,
    Snare,
    Tom1,
    Tom2,
    Tom3,
    Bass,
}

impl Instr {
    /// Display order (top to bottom), like the grid sheets.
    pub const ALL: [Instr; 7] = [
        Instr::Crash,
        Instr::HiHat,
        Instr::Snare,
        Instr::Tom1,
        Instr::Tom2,
        Instr::Tom3,
        Instr::Bass,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Instr::Crash => "Crash / Cymbal",
            Instr::HiHat => "Hi-Hat",
            Instr::Snare => "Snare",
            Instr::Tom1 => "Tom 1",
            Instr::Tom2 => "Tom 2",
            Instr::Tom3 => "Tom 3 (floor)",
            Instr::Bass => "Bass Dr.",
        }
    }

    pub fn short(self) -> &'static str {
        match self {
            Instr::Crash => "Crash",
            Instr::HiHat => "Hi-Hat",
            Instr::Snare => "Snare",
            Instr::Tom1 => "Tom 1",
            Instr::Tom2 => "Tom 2",
            Instr::Tom3 => "Tom 3",
            Instr::Bass => "Bass Dr.",
        }
    }

    /// Position on the staff in half line-spaces above the bottom line.
    pub fn staff_pos(self) -> i32 {
        match self {
            Instr::Bass => 1,
            Instr::Tom3 => 3,
            Instr::Snare => 5,
            Instr::Tom2 => 6,
            Instr::Tom1 => 7,
            Instr::HiHat => 9,
            Instr::Crash => 10,
        }
    }

    pub fn is_cymbal(self) -> bool {
        matches!(self, Instr::HiHat | Instr::Crash)
    }

    pub fn color(self) -> Color32 {
        match self {
            Instr::Crash => Color32::from_rgb(240, 200, 90),
            Instr::HiHat => Color32::from_rgb(120, 200, 240),
            Instr::Snare => Color32::from_rgb(240, 120, 120),
            Instr::Tom1 => Color32::from_rgb(170, 140, 240),
            Instr::Tom2 => Color32::from_rgb(140, 120, 220),
            Instr::Tom3 => Color32::from_rgb(110, 100, 200),
            Instr::Bass => Color32::from_rgb(130, 220, 140),
        }
    }

    /// Computer-keyboard stand-in for each pad (for trying the app without the drum).
    pub fn keys(self) -> &'static [Key] {
        match self {
            Instr::Crash => &[Key::C],
            Instr::HiHat => &[Key::H],
            Instr::Snare => &[Key::S],
            Instr::Tom1 => &[Key::Num1],
            Instr::Tom2 => &[Key::Num2],
            Instr::Tom3 => &[Key::Num3],
            Instr::Bass => &[Key::B, Key::Space],
        }
    }

    pub fn key_label(self) -> &'static str {
        match self {
            Instr::Crash => "C",
            Instr::HiHat => "H",
            Instr::Snare => "S",
            Instr::Tom1 => "1",
            Instr::Tom2 => "2",
            Instr::Tom3 => "3",
            Instr::Bass => "B / Space",
        }
    }

    /// Starting guess: legend pad numbers (1 Bass, 2 Snare, 3 Tom1, 4 Tom2, 5 Tom3, 6 Hi-Hat)
    /// in the order of the notes the drum sends (60 62 64 65 67 69). Use Learn to confirm.
    pub fn default_note(self) -> Option<u8> {
        match self {
            Instr::Bass => Some(60),
            Instr::Snare => Some(62),
            Instr::Tom1 => Some(64),
            Instr::Tom2 => Some(65),
            Instr::Tom3 => Some(67),
            Instr::HiHat => Some(69),
            Instr::Crash => None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Groove {
    pub id: String,
    pub name: String,
    /// group the groove belongs to (e.g. "1 Bar Groove Examples")
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub builtin: bool,
    /// time signature (4/4 if not set)
    #[serde(default)]
    pub sig: TimeSig,
    pub steps_per_bar: usize,
    pub bars: usize,
    /// (instrument, global step index)
    pub hits: Vec<(Instr, usize)>,
    /// right / left hand under the notes: (global step index, 'R' or 'L')
    #[serde(default)]
    pub sticking: Vec<(usize, char)>,
}

impl Groove {
    pub fn total_steps(&self) -> usize {
        self.steps_per_bar * self.bars
    }
    pub fn has(&self, i: Instr, step: usize) -> bool {
        self.hits.iter().any(|&(a, s)| a == i && s == step)
    }
    pub fn toggle(&mut self, i: Instr, step: usize) {
        if let Some(p) = self.hits.iter().position(|&(a, s)| a == i && s == step) {
            self.hits.remove(p);
        } else {
            self.hits.push((i, step));
            self.hits.sort_by_key(|&(a, s)| (s, a));
        }
    }
    pub fn used_instruments(&self) -> Vec<Instr> {
        Instr::ALL
            .iter()
            .copied()
            .filter(|i| self.hits.iter().any(|&(a, _)| a == *i))
            .collect()
    }
    /// Move every note and hand marking with `f` (dropped when it returns None).
    fn remap(&mut self, f: impl Fn(usize) -> Option<usize>) {
        self.hits = self.hits.iter().filter_map(|&(i, st)| f(st).map(|n| (i, n))).collect();
        self.hits.sort_by_key(|&(a, s)| (s, a));
        self.sticking = self.sticking.iter().filter_map(|&(st, h)| f(st).map(|n| (n, h))).collect();
        self.sticking.sort_by_key(|x| x.0);
        self.sticking.dedup_by_key(|x| x.0);
    }
    pub fn set_steps_per_bar(&mut self, n: usize) {
        if n == self.steps_per_bar {
            return;
        }
        let old = self.steps_per_bar;
        // keep each note at the same fraction of the bar
        self.remap(|st| {
            let num = (st % old) * n;
            (num % old == 0).then(|| (st / old) * n + num / old)
        });
        self.steps_per_bar = n;
    }
    pub fn set_bars(&mut self, bars: usize) {
        let bars = bars.clamp(1, 8);
        let spb = self.steps_per_bar;
        if bars > self.bars {
            // copy the last bar forward so a new bar starts from something useful
            let last = self.bars - 1;
            let src: Vec<(Instr, usize)> = self.hits.iter().filter(|&&(_, s)| s / spb == last).copied().collect();
            let hs: Vec<(usize, char)> = self.sticking.iter().filter(|x| x.0 / spb == last).copied().collect();
            for b in self.bars..bars {
                for &(i, s) in &src {
                    self.hits.push((i, b * spb + s % spb));
                }
                for &(s, h) in &hs {
                    self.sticking.push((b * spb + s % spb, h));
                }
            }
            self.hits.sort_by_key(|&(a, s)| (s, a));
            self.sticking.sort_by_key(|x| x.0);
        } else {
            let limit = bars * spb;
            self.remap(|st| (st < limit).then_some(st));
        }
        self.bars = bars;
    }
    pub fn hand(&self, step: usize) -> Option<char> {
        self.sticking.iter().find(|x| x.0 == step).map(|x| x.1)
    }
    /// Click cycle for the hand row: none -> R -> L -> none.
    pub fn cycle_hand(&mut self, step: usize) {
        let next = match self.hand(step) {
            None => Some('R'),
            Some('R') => Some('L'),
            _ => None,
        };
        self.sticking.retain(|x| x.0 != step);
        if let Some(h) = next {
            self.sticking.push((step, h));
            self.sticking.sort_by_key(|x| x.0);
        }
    }
    /// Grid steps per beat (beat = the bottom note of the time signature).
    pub fn steps_per_beat(&self) -> usize {
        (self.steps_per_bar / self.sig.num.max(1) as usize).max(1)
    }
    /// Note value of one grid step: 8 = eighths, 16 = sixteenths.
    pub fn grid_note(&self) -> u8 {
        (self.sig.den as usize * self.steps_per_beat()) as u8
    }
    /// Switch between 8ths and 16ths, keeping the notes in place.
    pub fn set_grid_note(&mut self, note: u8) {
        let spb = self.sig.num as usize * self.sig.steps_per_beat(note);
        self.set_steps_per_bar(spb);
    }
    /// Change the time signature. The grid keeps its note value (8ths stay 8ths);
    /// notes that no longer fit into a bar are dropped.
    pub fn set_sig(&mut self, sig: TimeSig) {
        if sig == self.sig {
            return;
        }
        let note = self.grid_note().max(sig.den);
        let old_spb = self.steps_per_bar;
        let new_spb = sig.num as usize * sig.steps_per_beat(note);
        // position of each note counted in grid notes from the start of its bar
        let old_note = self.grid_note() as usize;
        let note = note as usize;
        self.remap(|st| {
            let num = (st % old_spb) * note;
            if num % old_note != 0 {
                return None;
            }
            let p = num / old_note;
            (p < new_spb).then(|| (st / old_spb) * new_spb + p)
        });
        self.sig = sig;
        self.steps_per_bar = new_spb;
    }
    pub fn count_label(&self, step: usize) -> String {
        let pos = step % self.steps_per_bar;
        let per = self.steps_per_beat();
        let beat = pos / per + 1;
        let sub = pos % per;
        match (per, sub) {
            (_, 0) => format!("{beat}"),
            (2, _) => "+".into(),
            (3, 1) => "+".into(),
            (3, _) => "a".into(),
            (4, 1) => "e".into(),
            (4, 2) => "+".into(),
            (4, _) => "a".into(),
            _ => ".".into(),
        }
    }
}

/// Time signature, e.g. 4/4, 3/4, 6/8. The tempo (BPM) counts the bottom note.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct TimeSig {
    pub num: u8,
    pub den: u8,
}

impl Default for TimeSig {
    fn default() -> Self {
        TimeSig { num: 4, den: 4 }
    }
}

impl TimeSig {
    pub const COMMON: [(u8, u8); 10] = [(4, 4), (3, 4), (2, 4), (5, 4), (6, 4), (6, 8), (7, 8), (9, 8), (12, 8), (7, 16)];
    pub fn label(&self) -> String {
        format!("{}/{}", self.num, self.den)
    }
    /// Grid steps per beat for 8th or 16th notes.
    pub fn steps_per_beat(&self, note: u8) -> usize {
        (note as usize / self.den.max(1) as usize).max(1)
    }
    pub fn beats(&self) -> usize {
        self.num.max(1) as usize
    }
}

pub const GROUP_1BAR: &str = "1 Bar Groove Examples";
pub const GROUP_2BAR: &str = "2 Bar Groove Examples";
pub const NO_GROUP: &str = "My grooves";
pub const GROUP_FILLS: &str = "First Fills";
pub const GROUP_SNARE: &str = "Snare Variations - 1 Bar";
pub const GROUP_SNARE2: &str = "Snare Variations - 2 Bar";
pub const GROUP_KICKSNARE: &str = "Kick and Snare Combinations";
pub const GROUP_COMBO: &str = "Fill Variations - Combo Rhythms";

/// Grooves from the bass drum grid sheet: pages 1-3 (one bar) and pages 6-7 (two bars).
/// Hi-hat on every 8th note, snare on 2 and 4; only the bass drum changes.
pub fn builtin_grooves() -> Vec<Groove> {
    let mk = |id: &str, name: &str, group: &str, bars: usize, bass: &[usize]| {
        let mut hits: Vec<(Instr, usize)> = (0..8 * bars).map(|s| (Instr::HiHat, s)).collect();
        for b in 0..bars {
            hits.push((Instr::Snare, b * 8 + 2));
            hits.push((Instr::Snare, b * 8 + 6));
        }
        for &b in bass {
            hits.push((Instr::Bass, b));
        }
        hits.sort_by_key(|&(a, s)| (s, a));
        Groove { id: id.into(), name: name.into(), group: group.into(), builtin: true, sig: TimeSig::default(), steps_per_bar: 8, bars, hits, sticking: Vec::new() }
    };
    vec![
        mk("ex1", "Ex 1", GROUP_1BAR, 1, &[0, 4, 5]),
        mk("ex2", "Ex 2", GROUP_1BAR, 1, &[0, 1, 4, 5]),
        mk("ex3", "Ex 3", GROUP_1BAR, 1, &[0, 5]),
        mk("ex4", "Ex 4", GROUP_1BAR, 1, &[0, 3, 4, 7]),
        mk("ex5", "Ex 5", GROUP_1BAR, 1, &[0, 3, 4]),
        mk("ex6", "Ex 6", GROUP_1BAR, 1, &[0, 2, 4, 6]),
        mk("ex7", "Ex 7", GROUP_2BAR, 2, &[0, 4, 8, 12, 13]),
        mk("ex8", "Ex 8", GROUP_2BAR, 2, &[0, 5, 8, 12, 13]),
        mk("ex9", "Ex 9", GROUP_2BAR, 2, &[0, 4, 8, 12, 15]),
        mk("ex10", "Ex 10", GROUP_2BAR, 2, &[0, 5, 8, 13, 15]),
    ]
    .into_iter()
    .chain(first_fills())
    .chain(snare_variations())
    .chain(kick_snare())
    .chain(combo_fills())
    .collect()
}

/// The "Groove Variations - Snare Drum" sheet: pages 1-3 (seven 1-bar grooves) and
/// pages 5-6 (five 2-bar grooves). Hi-hat on every 8th note, bass drum on 1 and 3 of
/// every bar; only the snare changes.
fn snare_variations() -> Vec<Groove> {
    let mk = |id: &str, name: &str, group: &str, bars: usize, snare: &[usize]| {
        let mut hits: Vec<(Instr, usize)> = (0..8 * bars).map(|s| (Instr::HiHat, s)).collect();
        for b in 0..bars {
            hits.extend([(Instr::Bass, b * 8), (Instr::Bass, b * 8 + 4)]);
        }
        hits.extend(snare.iter().map(|&s| (Instr::Snare, s)));
        hits.sort_by_key(|&(a, s)| (s, a));
        Groove { id: id.into(), name: name.into(), group: group.into(), builtin: true, sig: TimeSig::default(), steps_per_bar: 8, bars, hits, sticking: Vec::new() }
    };
    let (one, two) = (GROUP_SNARE, GROUP_SNARE2);
    vec![
        mk("sv1", "Ex 1", one, 1, &[2, 3, 6]),
        mk("sv2", "Ex 2", one, 1, &[2, 6, 7]),
        mk("sv3", "Ex 3", one, 1, &[3, 6]),
        mk("sv4", "Ex 4", one, 1, &[2, 3, 5, 6, 7]),
        mk("sv5", "Ex 5", one, 1, &[0, 2, 4, 6]),
        mk("sv6", "Ex 6", one, 1, &[1, 3, 5, 7]),
        mk("sv7", "Ex 7", one, 1, &[1, 3, 6]),
        mk("sv8", "Ex 8", two, 2, &[2, 3, 6, 10, 11, 13, 14, 15]),
        mk("sv9", "Ex 9", two, 2, &[2, 6, 10, 13, 14, 15]),
        mk("sv10", "Ex 10", two, 2, &[3, 6, 10, 14, 15]),
        mk("sv11", "Ex 11", two, 2, &[2, 6, 10, 13, 15]),
        mk("sv12", "Ex 12", two, 2, &[1, 3, 6, 10, 14, 15]),
    ]
}

/// Same sheet, pages 8-9 "Kick and Snare Combinations": four 1-bar grooves where both the
/// bass drum and the snare move. Hi-hat on every 8th note.
fn kick_snare() -> Vec<Groove> {
    let mk = |id: &str, name: &str, bass: &[usize], snare: &[usize]| {
        let mut hits: Vec<(Instr, usize)> = (0..8).map(|s| (Instr::HiHat, s)).collect();
        hits.extend(bass.iter().map(|&s| (Instr::Bass, s)));
        hits.extend(snare.iter().map(|&s| (Instr::Snare, s)));
        hits.sort_by_key(|&(a, s)| (s, a));
        Groove { id: id.into(), name: name.into(), group: GROUP_KICKSNARE.into(), builtin: true, sig: TimeSig::default(), steps_per_bar: 8, bars: 1, hits, sticking: Vec::new() }
    };
    vec![
        mk("ks13", "Ex 13", &[0, 5], &[2, 3, 6]),
        mk("ks14", "Ex 14", &[1, 2, 4, 5, 7], &[0, 3, 6]),
        mk("ks15", "Ex 15", &[0, 1, 3, 4, 6], &[2, 5, 7]),
        mk("ks16", "Ex 16", &[0, 2, 4, 6], &[0, 2, 4, 6]),
    ]
}

/// The "Fill Variations - Combination Rhythms" sheet: seven 2-bar exercises. Bar 1 is the
/// basic groove; bar 2 mixes quarter and eighth notes on snare and toms
/// (red = high tom, green = mid tom, pink = floor tom on the sheet).
fn combo_fills() -> Vec<Groove> {
    use Instr::*;
    let groove = |from: usize, to: usize| -> Vec<(Instr, usize)> {
        let mut v: Vec<(Instr, usize)> = (from..to).map(|s| (HiHat, s)).collect();
        for s in (from..to).step_by(4) {
            v.push((Bass, s));
        }
        for s in (from + 2..to).step_by(4) {
            v.push((Snare, s));
        }
        v
    };
    let mk = |id: &str, name: &str, bar2: Vec<(Instr, usize)>| {
        let mut hits = [groove(0, 8), bar2].concat();
        hits.sort_by_key(|&(a, s)| (s, a));
        Groove { id: id.into(), name: name.into(), group: GROUP_COMBO.into(), builtin: true, sig: TimeSig::default(), steps_per_bar: 8, bars: 2, hits, sticking: Vec::new() }
    };
    let half = || -> Vec<(Instr, usize)> { groove(8, 12) };
    vec![
        mk("cf1", "Ex 1", vec![(Snare, 8), (Snare, 9), (Tom1, 10), (Tom1, 11), (Tom3, 12), (Tom3, 14)]),
        mk("cf2", "Ex 2", vec![(Snare, 8), (Snare, 10), (Tom1, 12), (Tom1, 13), (Tom2, 14), (Tom2, 15)]),
        mk("cf3", "Ex 3", vec![(Snare, 8), (Tom1, 10), (Snare, 12), (Snare, 13), (Tom3, 14)]),
        mk("cf4", "Ex 4", vec![(Tom1, 8), (Tom2, 10), (Tom2, 11), (Snare, 12), (Tom3, 12), (Snare, 14), (Tom3, 14)]),
        mk("cf5", "Ex 5", [half(), vec![(Tom1, 12), (Tom1, 13), (Tom2, 14), (Tom2, 15)]].concat()),
        mk("cf6", "Ex 6", [half(), vec![(Snare, 12)]].concat()),
        mk("cf7", "Ex 7", [half(), vec![(Snare, 12), (Snare, 14), (Snare, 15)]].concat()),
    ]
}

/// Groups that come with the app (the person can't move their own grooves into them).
pub fn is_builtin_group(name: &str) -> bool {
    [GROUP_1BAR, GROUP_2BAR, GROUP_FILLS, GROUP_SNARE, GROUP_SNARE2, GROUP_KICKSNARE, GROUP_COMBO].contains(&name)
}

/// The "Your First Fills" sheet: five 2-bar exercises with the hands written under the notes.
fn first_fills() -> Vec<Groove> {
    use Instr::*;
    let groove_bar = |crash: bool| -> Vec<(Instr, usize)> {
        let mut v: Vec<(Instr, usize)> = (0..8).map(|s| (if s == 0 && crash { Crash } else { HiHat }, s)).collect();
        v.extend([(Bass, 0), (Bass, 4), (Snare, 2), (Snare, 6)]);
        v
    };
    let rl = |from: usize, to: usize| -> Vec<(usize, char)> { (from..to).map(|s| (s, if s % 2 == 0 { 'R' } else { 'L' })).collect() };
    let around = |order: &[Instr], from: usize| -> Vec<(Instr, usize)> {
        order.iter().enumerate().flat_map(|(k, i)| [(*i, from + 2 * k), (*i, from + 2 * k + 1)]).collect()
    };
    let mk = |id: &str, name: &str, hits: Vec<(Instr, usize)>, sticking: Vec<(usize, char)>| {
        let mut hits = hits;
        hits.sort_by_key(|&(a, s)| (s, a));
        Groove {
            id: id.into(),
            name: name.into(),
            group: GROUP_FILLS.into(),
            builtin: true,
            sig: TimeSig::default(),
            steps_per_bar: 8,
            bars: 2,
            hits,
            sticking,
        }
    };
    let snare8 = |from: usize| -> Vec<(Instr, usize)> { (from..from + 8).map(|s| (Snare, s)).collect() };
    let mut st1: Vec<(usize, char)> = (0..8).map(|s| (s, 'R')).collect();
    st1.extend(rl(8, 16));
    vec![
        mk("ff1", "Ex 1", (0..16).map(|s| (Snare, s)).collect(), st1),
        mk("ff2", "Ex 2", [groove_bar(false), snare8(8)].concat(), rl(8, 16)),
        mk("ff3", "Ex 3", [groove_bar(true), snare8(8)].concat(), rl(8, 16)),
        mk("ff4", "Ex 4", [groove_bar(false), around(&[Snare, Tom1, Tom2, Tom3], 8)].concat(), rl(8, 16)),
        mk("ff5", "Ex 5", [around(&[Snare, Tom1, Tom2, Tom3], 0), around(&[Tom3, Tom2, Tom1, Snare], 8)].concat(), rl(0, 16)),
    ]
}

impl Groove {
    pub fn group_name(&self) -> &str {
        if self.group.trim().is_empty() {
            NO_GROUP
        } else {
            &self.group
        }
    }
    /// "Ex 3 (1 Bar Groove Examples)"
    pub fn full_name(&self) -> String {
        if self.sig == TimeSig::default() {
            format!("{}  ({})", self.name, self.group_name())
        } else {
            format!("{}  {}  ({})", self.name, self.sig.label(), self.group_name())
        }
    }
}

/// File format for saving and loading one groove or a whole group.
#[derive(Serialize, Deserialize)]
pub struct GrooveFile {
    pub app: String,
    #[serde(default)]
    pub group: Option<String>,
    pub grooves: Vec<Groove>,
}

/// Group names in display order: built-in groups first, then the person's own.
pub fn group_order(grooves: &[Groove]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for g in grooves {
        let n = g.group_name().to_string();
        if !v.contains(&n) {
            v.push(n);
        }
    }
    v
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];
    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Medium => "Medium",
            Difficulty::Hard => "Hard",
        }
    }
    /// (perfect window, good window) in seconds, each side of the note
    pub fn windows(self) -> (f64, f64) {
        match self {
            Difficulty::Easy => (0.050, 0.120),
            Difficulty::Medium => (0.040, 0.090),
            Difficulty::Hard => (0.025, 0.060),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct SongSetup {
    pub file: String,
    pub bpm: f32,
    /// time signature of the song (4/4 if not set)
    #[serde(default)]
    pub sig: TimeSig,
    /// Seconds into the song where bar 1 of the groove starts.
    pub offset: f32,
    pub easy: Option<String>,
    pub medium: Option<String>,
    pub hard: Option<String>,
    /// practice speed: the song, the bars and the click play at bpm x speed (1.0 = normal);
    /// the song's own tempo stays as it is
    #[serde(default = "one")]
    pub speed: f32,
}

fn one() -> f32 {
    1.0
}

impl SongSetup {
    /// The tempo the song is played at in practice.
    pub fn play_bpm(&self) -> f32 {
        self.bpm * self.speed
    }
    pub fn slot(&self, d: Difficulty) -> &Option<String> {
        match d {
            Difficulty::Easy => &self.easy,
            Difficulty::Medium => &self.medium,
            Difficulty::Hard => &self.hard,
        }
    }
    pub fn slot_mut(&mut self, d: Difficulty) -> &mut Option<String> {
        match d {
            Difficulty::Easy => &mut self.easy,
            Difficulty::Medium => &mut self.medium,
            Difficulty::Hard => &mut self.hard,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Config {
    pub midi_port: Option<String>,
    pub pad_map: Vec<(Instr, u8)>,
    pub grooves: Vec<Groove>,
    pub music_dir: String,
    pub songs: Vec<SongSetup>,
    pub last_song: Option<String>,
    pub click_volume: f32,
    pub song_volume: f32,
    pub dry_bpm: f32,
    /// length of a run in seconds; None = endless (until stopped / the song ends)
    #[serde(default = "default_run_secs")]
    pub run_secs: Option<f32>,
    pub dry_groove: Option<String>,
    pub latency_ms: f32,
    /// show right / left hand under the notes
    #[serde(default = "yes")]
    pub show_hands: bool,
    /// count in one bar after the first hit, before the song / groove starts
    #[serde(default = "yes")]
    pub count_in: bool,
}

fn yes() -> bool {
    true
}

fn default_run_secs() -> Option<f32> {
    Some(60.0)
}

impl Default for Config {
    fn default() -> Self {
        Config {
            midi_port: None,
            pad_map: Instr::ALL
                .iter()
                .filter_map(|i| i.default_note().map(|n| (*i, n)))
                .collect(),
            grooves: Vec::new(),
            music_dir: "/Users/gernotglawe/letsanders/craftnorddrum/music".into(),
            songs: Vec::new(),
            last_song: Some("This Is the Place - Red Hot Chili Peppers.mp3".into()),
            click_volume: 0.6,
            song_volume: 0.8,
            dry_bpm: 80.0,
            run_secs: default_run_secs(),
            dry_groove: Some("ex1".into()),
            latency_ms: 0.0,
            show_hands: true,
            count_in: true,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("NordDrum Trainer").join("settings.json")
    }
    pub fn load() -> Config {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    pub fn save(&self) {
        let p = Self::path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }
    pub fn instr_for_note(&self, note: u8) -> Option<Instr> {
        self.pad_map.iter().find(|(_, n)| *n == note).map(|(i, _)| *i)
    }
    pub fn note_for(&self, i: Instr) -> Option<u8> {
        self.pad_map.iter().find(|(a, _)| *a == i).map(|(_, n)| *n)
    }
    pub fn assign(&mut self, i: Instr, note: u8) {
        self.pad_map.retain(|(a, n)| *a != i && *n != note);
        self.pad_map.push((i, note));
    }
    pub fn unassign(&mut self, i: Instr) {
        self.pad_map.retain(|(a, _)| *a != i);
    }
    pub fn song(&self, file: &str) -> Option<&SongSetup> {
        self.songs.iter().find(|s| s.file == file)
    }
    pub fn song_mut(&mut self, file: &str) -> Option<&mut SongSetup> {
        self.songs.iter_mut().find(|s| s.file == file)
    }
}
