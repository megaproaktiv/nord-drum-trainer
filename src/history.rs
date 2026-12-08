//! Practice history: one record per finished run, saved next to the settings.
use chrono::{DateTime, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Record {
    /// unix time (seconds) when the run ended
    pub when: i64,
    pub title: String,
    pub groove: String,
    pub mode: String,
    pub level: String,
    pub bpm: f32,
    /// seconds actually played
    pub secs: f32,
    pub points: i64,
    /// 0..1
    pub accuracy: f32,
    pub perfect: u32,
    pub good: u32,
    pub miss: u32,
    pub extra: u32,
    pub best_streak: u32,
}

impl Record {
    pub fn local(&self) -> DateTime<Local> {
        Local
            .timestamp_opt(self.when, 0)
            .single()
            .unwrap_or_else(Local::now)
    }
    pub fn date(&self) -> NaiveDate {
        self.local().date_naive()
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct History {
    pub records: Vec<Record>,
}

/// Summary of several records (a day, a week or a month).
#[derive(Default, Clone, Copy)]
pub struct Summary {
    pub runs: usize,
    pub points: i64,
    pub best_points: i64,
    /// average accuracy weighted by the number of judged notes (0..1)
    pub accuracy: f64,
    pub secs: f64,
}

impl History {
    pub fn path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("NordDrum Trainer").join("history.json")
    }
    pub fn load() -> History {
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
    pub fn on_day(&self, d: NaiveDate) -> Vec<&Record> {
        let mut v: Vec<&Record> = self.records.iter().filter(|r| r.date() == d).collect();
        v.sort_by_key(|r| r.when);
        v
    }
    pub fn summary_between(&self, from: NaiveDate, to_incl: NaiveDate) -> Summary {
        summarize(self.records.iter().filter(|r| {
            let d = r.date();
            d >= from && d <= to_incl
        }))
    }
}

pub fn summarize<'a>(it: impl Iterator<Item = &'a Record>) -> Summary {
    let mut s = Summary::default();
    let mut weight = 0.0f64;
    let mut acc = 0.0f64;
    for r in it {
        s.runs += 1;
        s.points += r.points;
        s.best_points = s.best_points.max(r.points);
        s.secs += r.secs as f64;
        let w = (r.perfect + r.good + r.miss).max(1) as f64;
        weight += w;
        acc += r.accuracy as f64 * w;
    }
    if weight > 0.0 {
        s.accuracy = acc / weight;
    }
    s
}

/// Made-up practice days, only for the screenshot check of the History screen.
pub fn sample() -> History {
    let now = Local::now();
    let mut records = Vec::new();
    let day = 86400i64;
    for (i, back) in [0i64, 1, 2, 4, 5, 8, 9, 12, 15, 16, 20].iter().enumerate() {
        for k in 0..(1 + i % 3) {
            let acc = 0.45 + ((i * 7 + k * 3) % 10) as f32 * 0.05;
            let n = 120 + (i as u32 * 13) % 90;
            let perfect = (n as f32 * acc * 0.7) as u32;
            let good = (n as f32 * acc * 0.6) as u32 - perfect.min((n as f32 * acc * 0.6) as u32);
            records.push(Record {
                when: now.timestamp() - back * day - k as i64 * 1800,
                title: if k % 2 == 0 { "Dry practice (metronome only)".into() } else { "Sample song".into() },
                groove: "1 Bar Groove - Ex 1".into(),
                mode: if k % 2 == 0 { "Dry".into() } else { "Song".into() },
                level: "Easy".into(),
                bpm: 80.0 + k as f32 * 10.0,
                secs: 60.0,
                points: (perfect * 100 + good * 50) as i64,
                accuracy: acc,
                perfect,
                good,
                miss: n.saturating_sub(perfect + good),
                extra: (i % 4) as u32,
                best_streak: 10 + i as u32,
            });
        }
    }
    History { records }
}
