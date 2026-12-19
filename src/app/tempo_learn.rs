//! Tempo & beat learn: play the song, hit a pad on every beat, and get tempo and shift
//! from the taps (the warm-up at the start is left out, stray taps are dropped).
use super::*;
use egui::{pos2, Align2, FontId, Rect, Sense, Stroke};

pub struct TempoLearn {
    pub secs: f32,
    pub start_at: f32,
    pub click: bool,
    pub running: bool,
    pub end_t: f64,
    pub begin_t: f64,
    /// (song time, pad: MIDI note, or 1000 + instrument for keys)
    pub taps: Vec<(f64, u16)>,
    pub result: Option<LearnResult>,
    pub msg: Option<String>,
}

impl Default for TempoLearn {
    fn default() -> Self {
        TempoLearn {
            secs: 30.0,
            start_at: 0.0,
            click: false,
            running: false,
            end_t: 0.0,
            begin_t: 0.0,
            taps: Vec::new(),
            result: None,
            msg: None,
        }
    }
}

pub struct LearnResult {
    pub bpm: f64,
    pub offset: f64,
    pub old_bpm: f64,
    pub old_offset: f64,
    /// (tap time, distance from the beat in s, used for the tempo, counted in the score)
    pub taps: Vec<(f64, f64, bool, bool)>,
    /// marks hits from the beat-1 pad (same order as `taps`)
    pub beat1: Vec<bool>,
    /// how the hits were read, in words
    pub mode_text: String,
    pub used: usize,
    pub spread_ms: f64,
    pub perfect: u32,
    pub good: u32,
    pub off: u32,
    pub points: i64,
    pub accuracy: f64,
    pub win: (f64, f64),
}

pub struct Fit {
    /// time of beat 0
    pub phase: f64,
    pub period: f64,
    pub residuals: Vec<f64>,
    /// beat number of each tap (taps sorted by time)
    pub ks: Vec<f64>,
    pub used: Vec<bool>,
    pub warmup: Vec<bool>,
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if v.is_empty() {
        0.0
    } else {
        v[v.len() / 2]
    }
}

fn regress(ks: &[f64], ts: &[f64], use_: &[bool]) -> Option<(f64, f64)> {
    let n = use_.iter().filter(|u| **u).count() as f64;
    if n < 3.0 {
        return None;
    }
    let mk = ks.iter().zip(use_).filter(|(_, u)| **u).map(|(k, _)| k).sum::<f64>() / n;
    let mt = ts.iter().zip(use_).filter(|(_, u)| **u).map(|(t, _)| t).sum::<f64>() / n;
    let (mut num, mut den) = (0.0, 0.0);
    for i in 0..ks.len() {
        if use_[i] {
            num += (ks[i] - mk) * (ts[i] - mt);
            den += (ks[i] - mk) * (ks[i] - mk);
        }
    }
    if den <= 0.0 {
        return None;
    }
    let b = num / den;
    Some((mt - b * mk, b))
}

/// Fit a steady beat to taps (one tap per beat). The first quarter of the time is a warm-up
/// and is not used; taps far from the line are dropped and the line is fitted again.
pub fn fit_taps(taps: &[f64], min_taps: usize) -> Option<Fit> {
    let min_used = (min_taps * 3 / 4).max(3);
    if taps.len() < min_taps {
        return None;
    }
    let mut ts = taps.to_vec();
    ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let mut iv: Vec<f64> = ts.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.15).collect();
    if iv.len() < min_taps.saturating_sub(1).max(3) {
        return None;
    }
    let mut p = median(&mut iv);
    let span = ts[ts.len() - 1] - ts[0];
    let warm_end = ts[0] + span * 0.25;
    let warmup: Vec<bool> = ts.iter().map(|t| *t < warm_end).collect();
    let mut use_: Vec<bool> = warmup.iter().map(|w| !w).collect();
    if use_.iter().filter(|u| **u).count() < min_used {
        let from = if ts.len() - ts.len() / 4 >= min_used { ts.len() / 4 } else { 0 };
        use_ = (0..ts.len()).map(|i| i >= from).collect();
    }
    // number the beats tap by tap, so a slightly wrong first guess of the tempo can't add up;
    // a hit halfway between beats is not used as the reference for the next one
    let mut ks = vec![0.0f64; ts.len()];
    let (mut ref_t, mut ref_k) = (ts[0], 0.0f64);
    for i in 1..ts.len() {
        let x = (ts[i] - ref_t) / p;
        ks[i] = ref_k + x.round();
        if (x - x.round()).abs() < 0.3 {
            ref_t = ts[i];
            ref_k = ks[i];
        }
    }
    let mut a = ts[0];
    for _ in 0..4 {
        let (na, nb) = regress(&ks, &ts, &use_)?;
        a = na;
        p = nb;
        ks = ts.iter().map(|t| ((t - a) / p).round()).collect();
        let (na, nb) = regress(&ks, &ts, &use_)?;
        a = na;
        p = nb;
        let mut res: Vec<f64> = (0..ts.len()).filter(|i| use_[*i]).map(|i| (ts[i] - (a + ks[i] * p)).abs()).collect();
        let mad = median(&mut res) * 1.4826;
        let limit = (3.0 * mad).max(0.03);
        for i in 0..ts.len() {
            if !warmup[i] || use_[i] {
                use_[i] = (ts[i] - (a + ks[i] * p)).abs() <= limit && (!warmup[i] || use_.iter().filter(|u| **u).count() < min_used);
            }
        }
    }
    let residuals = (0..ts.len()).map(|i| ts[i] - (a + ks[i] * p)).collect();
    Some(Fit { phase: a, period: p, residuals, ks, used: use_, warmup })
}

impl App {
    pub(super) fn learn_start(&mut self) {
        let Some(song) = self.song.clone() else { return };
        let Some(setup) = self.setup().cloned() else { return };
        self.stop_preview();
        let l = &mut self.learn_tempo;
        let start = (l.start_at as f64).clamp(0.0, (song.duration() - 5.0).max(0.0));
        l.taps.clear();
        l.result = None;
        l.msg = None;
        l.begin_t = start;
        l.end_t = (start + l.secs as f64).min(song.duration());
        l.running = true;
        let click = l.click;
        self.engine.set_beats_per_bar(setup.sig.beats());
        self.engine.start(start, setup.bpm as f64, setup.offset as f64, true, click);
    }

    pub(super) fn learn_tick(&mut self) {
        if !self.learn_tempo.running {
            return;
        }
        let setup = self.setup().cloned();
        if let Some(s) = &setup {
            self.engine.update_live(s.bpm as f64, s.offset as f64, true, self.learn_tempo.click, self.cfg.song_volume, self.cfg.click_volume);
        }
        if self.engine.time() >= self.learn_tempo.end_t {
            self.learn_finish();
        }
    }

    fn pad_name(&self, key: u16) -> String {
        if key >= 1000 {
            Instr::ALL.get((key - 1000) as usize).map(|i| i.short().to_string()).unwrap_or_else(|| "key".into())
        } else {
            match self.cfg.instr_for_note(key as u8) {
                Some(i) => i.short().to_string(),
                None => format!("note {key}"),
            }
        }
    }

    pub(super) fn learn_finish(&mut self) {
        self.engine.stop();
        self.learn_tempo.running = false;
        let Some(setup) = self.setup().cloned() else { return };
        let mut taps = self.learn_tempo.taps.clone();
        taps.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let times: Vec<f64> = taps.iter().map(|t| t.0).collect();
        let old = setup.offset as f64;
        let old_period = 60.0 / setup.bpm as f64;
        let bpb = setup.sig.beats();

        // which pads were used, most hits first
        let mut counts: Vec<(u16, usize)> = Vec::new();
        for &(_, k) in &taps {
            match counts.iter_mut().find(|c| c.0 == k) {
                Some(c) => c.1 += 1,
                None => counts.push((k, 1)),
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1));
        let two_pads = counts.len() >= 2 && counts[1].1 >= 2;

        // beats per hit (1 = every beat, 4 = beat 1 of each bar, 8 = every second bar)
        let mut per_hit = 1usize;
        if !two_pads && times.len() >= 2 {
            let mut iv: Vec<f64> = times.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.15).collect();
            let r = median(&mut iv) / old_period;
            let mut cands = vec![1usize, 2, bpb, bpb * 2];
            cands.sort();
            cands.dedup();
            per_hit = cands
                .into_iter()
                .min_by(|a, b| ((r / *a as f64).ln().abs()).partial_cmp(&(r / *b as f64).ln().abs()).unwrap())
                .unwrap_or(1);
        }
        let min_taps = if per_hit >= bpb.max(3) { 4 } else { 8 };
        let Some(fit) = fit_taps(&times, min_taps) else {
            self.learn_tempo.msg = Some(format!(
                "Only {} hits - hit a pad on every beat (at least 8 hits), or on every beat 1 (at least 4 hits).",
                taps.len()
            ));
            return;
        };
        let beat = fit.period / per_hit as f64;
        let bpm = 60.0 / beat;
        if !(40.0..=240.0).contains(&bpm) {
            self.learn_tempo.msg = Some(format!("The hits give {bpm:.0} BPM, which is out of range. Try again."));
            return;
        }
        let bar = beat * bpb as f64;
        let place = |step: f64, anchor: f64| -> f64 {
            let mut o = anchor + ((old - anchor) / step).round() * step;
            while o < 0.0 {
                o += step;
            }
            o
        };
        let mut beat1 = vec![false; taps.len()];
        let (offset, mode_text) = if two_pads {
            // the pad with fewer hits marks beat 1, the other one the other beats
            let (a, b) = (counts[0].0, counts[1].0);
            let one = if counts[1].1 < counts[0].1 { b } else { taps[0].1 };
            let other = if one == a { b } else { a };
            let mut votes = vec![0usize; bpb];
            for (i, t) in taps.iter().enumerate() {
                if t.1 == one {
                    beat1[i] = true;
                    if fit.residuals[i].abs() < beat * 0.3 {
                        votes[(fit.ks[i].rem_euclid(bpb as f64)) as usize % bpb] += 1;
                    }
                }
            }
            let m = (0..bpb).max_by_key(|m| votes[*m]).unwrap_or(0) as f64;
            let anchor = fit.phase + m * beat;
            (place(bar, anchor), format!("Two pads: {} = beat 1, {} = the other beats. Bar 1 follows your beat-1 hits.", self.pad_name(one), self.pad_name(other)))
        } else {
            match per_hit {
                n if n == bpb && n >= 3 => {
                    beat1.iter_mut().for_each(|b| *b = true);
                    (place(bar, fit.phase), format!("One pad on beat 1 of every bar (one hit every {bpb} beats)."))
                }
                n if n == 2 * bpb && n >= 6 => {
                    beat1.iter_mut().for_each(|b| *b = true);
                    (place(bar, fit.phase), format!("One pad on beat 1 of every second bar (one hit every {} beats).", 2 * bpb))
                }
                1 => (place(beat, fit.phase), format!("One pad ({}) on every beat. Beat 1 stays where it was - use a second pad for beat 1 to set it too.", counts.first().map(|c| self.pad_name(c.0)).unwrap_or_default())),
                2 => (place(fit.period, fit.phase), "One pad on every second beat (beats 1 and 3).".to_string()),
                _ => (place(fit.period, fit.phase), format!("One pad, one hit every {per_hit} beats.")),
            }
        };
        let win = self.difficulty.windows();
        let sorted = times.clone();
        let (mut perfect, mut good, mut off) = (0u32, 0u32, 0u32);
        let mut list = Vec::new();
        let mut spread = Vec::new();
        for i in 0..sorted.len() {
            let r = fit.residuals[i];
            let counted = !fit.warmup[i];
            if counted {
                if r.abs() <= win.0 {
                    perfect += 1;
                } else if r.abs() <= win.1 {
                    good += 1;
                } else {
                    off += 1;
                }
            }
            if fit.used[i] {
                spread.push(r * r);
            }
            list.push((sorted[i], r, fit.used[i], counted));
        }
        let n = (perfect + good + off).max(1) as f64;
        let spread_ms = (spread.iter().sum::<f64>() / spread.len().max(1) as f64).sqrt() * 1000.0;
        self.learn_tempo.result = Some(LearnResult {
            bpm: (bpm * 100.0).round() / 100.0,
            offset,
            old_bpm: setup.bpm as f64,
            old_offset: old,
            used: fit.used.iter().filter(|u| **u).count(),
            taps: list,
            beat1,
            mode_text,
            spread_ms,
            perfect,
            good,
            off,
            points: perfect as i64 * 100 + good as i64 * 50,
            accuracy: (perfect as f64 + 0.5 * good as f64) / n,
            win,
        });
    }

    pub(super) fn tempo_learn_panel(&mut self, ui: &mut Ui) {
        let Some(file) = self.song_file.clone() else {
            ui.label("Choose a song first.");
            return;
        };
        let can = self.song.is_some() && self.cfg.song(&file).is_some() && !matches!(self.run, Run::Running | Run::Armed);
        let dur = self.song.as_ref().map(|s| s.duration()).unwrap_or(0.0) as f32;
        egui::Frame::new().fill(Color32::from_rgb(44, 48, 58)).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Tempo & beat learn").size(16.0).strong());
            ui.label(RichText::new("The song plays; hit along. Two pads: one pad on beat 1, another on the other beats - this sets tempo and where bar 1 is. One pad: on every beat, or only on beat 1 (every bar or every second bar - read from the current tempo and time signature). The first seconds are a warm-up and don't count.").color(Color32::from_gray(170)));
            let l = &mut self.learn_tempo;
            ui.add_enabled_ui(!l.running, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Length");
                    for v in [15.0f32, 30.0] {
                        if ui.add(egui::Button::new(format!("{v:.0} s")).selected(l.secs == v)).clicked() {
                            l.secs = v;
                        }
                    }
                    ui.label("or");
                    ui.add(egui::DragValue::new(&mut l.secs).speed(0.5).range(8.0..=120.0).fixed_decimals(0).suffix(" s")).on_hover_text("Drag or type any length");
                    ui.add_space(12.0);
                    ui.label("Start at");
                    ui.add(egui::DragValue::new(&mut l.start_at).speed(0.1).range(0.0..=dur.max(0.0)).fixed_decimals(1).suffix(" s"));
                    if ui.small_button("song start").clicked() {
                        l.start_at = 0.0;
                    }
                    ui.add_space(12.0);
                    ui.checkbox(&mut l.click, "Hear the old click");
                });
            });
            ui.horizontal(|ui| {
                if !self.learn_tempo.running {
                    let b = egui::Button::new(RichText::new("Start learning").strong().color(Color32::WHITE)).fill(Color32::from_rgb(170, 90, 30));
                    if ui.add_enabled(can, b).clicked() {
                        self.learn_start();
                    }
                } else {
                    let t = self.engine.time();
                    let l = &self.learn_tempo;
                    let frac = ((t - l.begin_t) / (l.end_t - l.begin_t).max(0.1)).clamp(0.0, 1.0);
                    let mut stop = false;
                    if ui.button("Stop and use the hits so far").clicked() {
                        stop = true;
                    }
                    ui.add(egui::ProgressBar::new(frac as f32).desired_width(220.0).text(format!("{:.0} s left", (l.end_t - t).max(0.0))));
                    let warm = t < l.begin_t + (l.end_t - l.begin_t) * 0.25;
                    ui.label(RichText::new(format!("{} hits{}", l.taps.len(), if warm { "  - warm-up" } else { "" })).strong().color(if warm { YELLOW } else { GREEN }));
                    if stop {
                        self.learn_finish();
                    }
                }
            });
            let l = &mut self.learn_tempo;
            if let Some(m) = &l.msg {
                ui.label(RichText::new(m).color(YELLOW));
            }
            let mut save = false;
            let mut discard = false;
            if let Some(r) = &l.result {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{:.2} BPM", r.bpm)).size(22.0).strong().color(ACCENT));
                    ui.label(RichText::new(format!("(was {:.2})", r.old_bpm)).color(Color32::from_gray(160)));
                    ui.add_space(16.0);
                    let d = (r.offset - r.old_offset) * 1000.0;
                    ui.label(RichText::new(format!("shift {:+.0} ms", d)).size(22.0).strong().color(ACCENT));
                    ui.label(RichText::new(format!("(bar 1 at {:.3} s, was {:.3} s)", r.offset, r.old_offset)).color(Color32::from_gray(160)));
                });
                ui.label(RichText::new(&r.mode_text).strong());
                ui.label(format!(
                    "{} of {} hits used for the tempo, steadiness \u{00B1}{:.0} ms.   Hit score: {} points, accuracy {:.0}%  ({} perfect, {} good, {} off - warm-up not counted)",
                    r.used,
                    r.taps.len(),
                    r.spread_ms,
                    r.points,
                    r.accuracy * 100.0,
                    r.perfect,
                    r.good,
                    r.off
                ));
                learn_chart(ui, r);
                ui.horizontal(|ui| {
                    let b = egui::Button::new(RichText::new("Save tempo and shift").strong().color(Color32::WHITE)).fill(Color32::from_rgb(40, 130, 80));
                    if ui.add(b).on_hover_text("Saves this tempo and shift for the song").clicked() {
                        save = true;
                    }
                    if ui.button("Discard").clicked() {
                        discard = true;
                    }
                });
            }
            if save {
                if let Some(r) = l.result.take() {
                    if let Some(s) = self.cfg.song_mut(&file) {
                        s.bpm = r.bpm as f32;
                        s.offset = r.offset as f32;
                    }
                    self.shift_anchor = Some(r.offset as f32);
                    self.dirty = true;
                    self.learn_tempo.msg = Some(format!("Saved for \"{}\": {:.2} BPM, bar 1 at {:.3} s.", song_title(&file), r.bpm, r.offset));
                }
            }
            if discard {
                self.learn_tempo.result = None;
            }
        });
    }
}

/// Each hit as a dot: left to right = time, up/down = early/late against the learned beat.
fn learn_chart(ui: &mut Ui, r: &LearnResult) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(w, 120.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, Color32::from_rgb(28, 30, 36));
    let range = (r.win.1 * 1.6).max(0.1);
    let y = |res: f64| rect.center().y - (res / range).clamp(-1.0, 1.0) as f32 * (rect.height() * 0.45);
    let band = |v: f64, col: Color32| {
        p.rect_filled(Rect::from_min_max(pos2(rect.left(), y(v)), pos2(rect.right(), y(-v))), 0.0, col);
    };
    band(r.win.1, Color32::from_rgba_unmultiplied(230, 190, 60, 22));
    band(r.win.0, Color32::from_rgba_unmultiplied(80, 200, 120, 30));
    p.line_segment([pos2(rect.left(), rect.center().y), pos2(rect.right(), rect.center().y)], Stroke::new(1.0_f32, Color32::from_gray(90)));
    if let (Some(first), Some(last)) = (r.taps.first(), r.taps.last()) {
        let span = (last.0 - first.0).max(0.1);
        let x = |t: f64| rect.left() + 10.0 + ((t - first.0) / span) as f32 * (rect.width() - 20.0);
        let warm_x = x(first.0 + span * 0.25);
        p.rect_filled(Rect::from_min_max(rect.min, pos2(warm_x, rect.bottom())), 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 70));
        p.text(pos2(rect.left() + 6.0, rect.top() + 4.0), Align2::LEFT_TOP, "warm-up", FontId::proportional(11.0), Color32::from_gray(140));
        for (idx, &(t, res, used, counted)) in r.taps.iter().enumerate() {
            let col = if !counted {
                Color32::from_gray(120)
            } else if res.abs() <= r.win.0 {
                GREEN
            } else if res.abs() <= r.win.1 {
                YELLOW
            } else {
                RED
            };
            let c = pos2(x(t), y(res));
            if used {
                p.circle_filled(c, 4.0, col);
            } else {
                p.circle_stroke(c, 4.0, Stroke::new(1.5_f32, col));
            }
            if r.beat1.get(idx).copied().unwrap_or(false) {
                p.circle_stroke(c, 7.5, Stroke::new(1.5_f32, Color32::WHITE));
            }
        }
    }
    if r.beat1.iter().any(|b| *b) {
        p.text(pos2(rect.left() + 70.0, rect.top() + 4.0), Align2::LEFT_TOP, "white ring = beat 1", FontId::proportional(11.0), Color32::from_gray(170));
    }
    p.text(pos2(rect.right() - 6.0, rect.top() + 4.0), Align2::RIGHT_TOP, "late", FontId::proportional(11.0), Color32::from_gray(140));
    p.text(pos2(rect.right() - 6.0, rect.bottom() - 4.0), Align2::RIGHT_BOTTOM, "early", FontId::proportional(11.0), Color32::from_gray(140));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_ignores_warmup_and_strays() {
        // true beat: 116.04 BPM starting at 0.268 s; 30 s of taps
        let period = 60.0 / 116.04;
        let mut taps = Vec::new();
        for k in 0..58 {
            let t = 0.268 + k as f64 * period;
            // shaky warm-up, then small wobble
            let wobble = if k < 10 { 0.06 * if k % 2 == 0 { 1.0 } else { -1.0 } } else { 0.008 * ((k * 7 % 5) as f64 - 2.0) / 2.0 };
            taps.push(t + wobble);
        }
        taps.push(0.268 + 30.5 * period); // stray hit between beats
        let fit = fit_taps(&taps, 8).unwrap();
        let bpm = 60.0 / fit.period;
        assert!((bpm - 116.04).abs() < 0.05, "bpm {bpm}");
        let phase_err = ((fit.phase - 0.268) / period).rem_euclid(1.0);
        let phase_err = phase_err.min(1.0 - phase_err) * period;
        assert!(phase_err < 0.006, "phase {phase_err}");
    }

    #[test]
    fn fit_bar_taps() {
        // one hit per bar at 100 BPM (2.4 s), 30 s
        let bar = 2.4;
        let taps: Vec<f64> = (0..12).map(|k| 1.0 + k as f64 * bar + if k < 3 { 0.05 } else { 0.0 }).collect();
        let fit = fit_taps(&taps, 4).unwrap();
        assert!((fit.period - bar).abs() < 0.002, "period {}", fit.period);
    }
}
