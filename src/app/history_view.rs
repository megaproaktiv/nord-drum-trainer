//! History screen: calendar of practice days, with scores per day, week and month.
use super::*;
use crate::history::{summarize, Record, Summary};
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use egui::{pos2, Align2, FontId, Rect, Sense, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq)]
pub enum HistSel {
    Day(NaiveDate),
    /// the Monday of the week
    Week(NaiveDate),
    /// first day of the month
    Month(NaiveDate),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Metric {
    Points,
    Accuracy,
}

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const MONTHS: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

pub fn first_of_month(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

fn monday_of(d: NaiveDate) -> NaiveDate {
    d.checked_sub_days(Days::new(d.weekday().num_days_from_monday() as u64)).unwrap_or(d)
}

fn days_in_month(first: NaiveDate) -> u32 {
    let next = first.checked_add_months(Months::new(1)).unwrap_or(first);
    (next - first).num_days().max(28) as u32
}

fn month_name(d: NaiveDate) -> String {
    format!("{} {}", MONTHS[(d.month0()) as usize], d.year())
}

fn fmt_secs(s: f64) -> String {
    let m = (s / 60.0).round() as i64;
    if m >= 60 {
        format!("{} h {} min", m / 60, m % 60)
    } else {
        format!("{m} min")
    }
}

/// A simple bar chart. Returns the index of a clicked bar.
fn bar_chart(ui: &mut Ui, labels: &[String], values: &[f64], metric: Metric, highlight: Option<usize>) -> Option<usize> {
    let w = ui.available_width();
    let h = 230.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, Color32::from_rgb(30, 33, 40));
    let plot = Rect::from_min_max(pos2(rect.left() + 52.0, rect.top() + 22.0), pos2(rect.right() - 12.0, rect.bottom() - 28.0));
    let max = match metric {
        Metric::Accuracy => 100.0,
        Metric::Points => {
            let m = values.iter().cloned().fold(0.0, f64::max).max(100.0);
            let mag = 10f64.powf(m.log10().floor());
            (m / mag).ceil() * mag
        }
    };
    for k in 0..=4 {
        let v = max * k as f64 / 4.0;
        let y = plot.bottom() - plot.height() * k as f32 / 4.0;
        p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0_f32, Color32::from_gray(55)));
        let txt = match metric {
            Metric::Accuracy => format!("{v:.0}%"),
            Metric::Points => format!("{v:.0}"),
        };
        p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, txt, FontId::proportional(11.0), Color32::from_gray(150));
    }
    let n = values.len().max(1);
    let slot = plot.width() / n as f32;
    let bw = (slot * 0.68).min(70.0);
    let label_every = if n > 16 { 2 } else { 1 };
    let mut clicked = None;
    for (i, v) in values.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let frac = (v / max).clamp(0.0, 1.0) as f32;
        let top = plot.bottom() - plot.height() * frac;
        let sel = highlight == Some(i);
        let col = if sel { Color32::from_rgb(255, 180, 90) } else { ACCENT };
        if *v > 0.0 {
            p.rect_filled(Rect::from_min_max(pos2(cx - bw / 2.0, top), pos2(cx + bw / 2.0, plot.bottom())), 3.0, col);
            let txt = match metric {
                Metric::Accuracy => format!("{v:.0}%"),
                Metric::Points => format!("{v:.0}"),
            };
            if n <= 16 || sel {
                p.text(pos2(cx, top - 3.0), Align2::CENTER_BOTTOM, txt, FontId::proportional(11.0), Color32::from_gray(230));
            }
        }
        if i % label_every == 0 || sel {
            if let Some(l) = labels.get(i) {
                p.text(pos2(cx, plot.bottom() + 6.0), Align2::CENTER_TOP, l, FontId::proportional(11.0), Color32::from_gray(180));
            }
        }
        if resp.clicked() {
            if let Some(pos) = resp.interact_pointer_pos() {
                if (pos.x - cx).abs() <= slot / 2.0 {
                    clicked = Some(i);
                }
            }
        }
    }
    clicked
}

fn metric_value(s: &Summary, metric: Metric) -> f64 {
    match metric {
        Metric::Points => s.points as f64,
        Metric::Accuracy => s.accuracy * 100.0,
    }
}

fn summary_line(ui: &mut Ui, s: &Summary) {
    ui.horizontal_wrapped(|ui| {
        for (label, value) in [
            ("Runs", format!("{}", s.runs)),
            ("Total points", format!("{}", s.points)),
            ("Best run", format!("{}", s.best_points)),
            ("Accuracy", format!("{:.0}%", s.accuracy * 100.0)),
            ("Practice time", fmt_secs(s.secs)),
        ] {
            egui::Frame::new().fill(Color32::from_rgb(48, 52, 62)).corner_radius(6.0).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(value).size(20.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new(label).small().color(Color32::from_gray(160)));
                });
            });
        }
    });
}

impl App {
    pub(super) fn ui_history(&mut self, ui: &mut Ui) {
        ui.heading("History: your practice calendar");
        ui.label("Every finished run is saved here. Circled days are days you practised. Click a day for its scores, a week number (left column) for the week, or the month name for the whole month.");
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(430.0);
                card(ui, |ui| self.calendar(ui));
                ui.add_space(8.0);
                card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Bars show").strong());
                        ui.selectable_value(&mut self.hist_metric, Metric::Points, "Points");
                        ui.selectable_value(&mut self.hist_metric, Metric::Accuracy, "Accuracy");
                    });
                    let all = summarize(self.history.records.iter());
                    ui.label(RichText::new(format!("All time: {} runs, {} points, {} practised", all.runs, all.points, fmt_secs(all.secs))).color(Color32::from_gray(170)));
                });
            });
            ui.vertical(|ui| card(ui, |ui| self.history_detail(ui)));
        });
    }

    fn calendar(&mut self, ui: &mut Ui) {
        let today = Local::now().date_naive();
        let first = self.hist_month;
        ui.horizontal(|ui| {
            if ui.button(RichText::new(" < ").size(16.0)).clicked() {
                self.hist_month = first.checked_sub_months(Months::new(1)).unwrap_or(first);
            }
            let sel = self.hist_sel == HistSel::Month(first);
            let b = egui::Button::new(RichText::new(month_name(first)).size(18.0).strong()).selected(sel).min_size(vec2(240.0, 30.0));
            if ui.add(b).on_hover_text("Show the whole month").clicked() {
                self.hist_sel = HistSel::Month(first);
            }
            if ui.button(RichText::new(" > ").size(16.0)).clicked() {
                self.hist_month = first.checked_add_months(Months::new(1)).unwrap_or(first);
            }
            if ui.button("Today").clicked() {
                self.hist_month = first_of_month(today);
                self.hist_sel = HistSel::Day(today);
            }
        });
        ui.add_space(6.0);
        let start = monday_of(first);
        let dim = days_in_month(first);
        let last = first.checked_add_days(Days::new(dim as u64 - 1)).unwrap_or(first);
        let weeks = ((last - start).num_days() / 7 + 1) as usize;
        let cw = 50.0;
        let ch = 46.0;
        let head = 24.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(cw * 8.0, head + ch * weeks as f32), Sense::click());
        let p = ui.painter_at(rect);
        let practised: std::collections::HashSet<NaiveDate> = self.history.records.iter().map(|r| r.date()).collect();
        if self.hist_sel == HistSel::Month(first) {
            p.rect_stroke(rect.shrink(1.0), 6.0, Stroke::new(2.0_f32, ACCENT), StrokeKind::Inside);
        }
        p.text(pos2(rect.left() + cw / 2.0, rect.top() + head / 2.0), Align2::CENTER_CENTER, "Week", FontId::proportional(12.0), Color32::from_gray(140));
        for (i, wd) in WEEKDAYS.iter().enumerate() {
            p.text(pos2(rect.left() + cw * (i as f32 + 1.5), rect.top() + head / 2.0), Align2::CENTER_CENTER, *wd, FontId::proportional(13.0), Color32::from_gray(170));
        }
        let hover = ui.ctx().pointer_hover_pos().filter(|p| rect.contains(*p));
        let mut click: Option<HistSel> = None;
        for w in 0..weeks {
            let monday = start.checked_add_days(Days::new(w as u64 * 7)).unwrap_or(start);
            let y = rect.top() + head + ch * w as f32;
            let row = Rect::from_min_size(pos2(rect.left(), y), vec2(cw * 8.0, ch));
            if self.hist_sel == HistSel::Week(monday) {
                p.rect_filled(row.shrink(2.0), 6.0, Color32::from_rgba_unmultiplied(240, 140, 50, 40));
                p.rect_stroke(row.shrink(2.0), 6.0, Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
            }
            let wk = Rect::from_min_size(pos2(rect.left(), y), vec2(cw, ch));
            let hov_wk = hover.map(|h| wk.contains(h)).unwrap_or(false);
            p.rect_filled(wk.shrink(5.0), 5.0, if hov_wk { Color32::from_gray(70) } else { Color32::from_gray(50) });
            p.text(wk.center(), Align2::CENTER_CENTER, format!("W{}", monday.iso_week().week()), FontId::proportional(13.0), Color32::from_gray(210));
            if resp.clicked() && hov_wk {
                click = Some(HistSel::Week(monday));
            }
            for d in 0..7 {
                let date = monday.checked_add_days(Days::new(d)).unwrap_or(monday);
                let cell = Rect::from_min_size(pos2(rect.left() + cw * (d as f32 + 1.0), y), vec2(cw, ch));
                let in_month = date.month() == first.month();
                let c = cell.center();
                let r = ch * 0.38;
                let hov = hover.map(|h| cell.contains(h)).unwrap_or(false);
                if self.hist_sel == HistSel::Day(date) {
                    p.circle_filled(c, r, Color32::from_rgb(170, 90, 30));
                } else if hov {
                    p.circle_filled(c, r, Color32::from_gray(60));
                }
                if practised.contains(&date) {
                    p.circle_stroke(c, r, Stroke::new(2.5_f32, if in_month { ACCENT } else { ACCENT.gamma_multiply(0.4) }));
                }
                let col = if !in_month {
                    Color32::from_gray(85)
                } else if date == today {
                    Color32::WHITE
                } else {
                    Color32::from_gray(205)
                };
                let size = if date == today { 17.0 } else { 15.0 };
                p.text(c, Align2::CENTER_CENTER, format!("{}", date.day()), FontId::proportional(size), col);
                if date == today {
                    p.line_segment([pos2(c.x - 7.0, c.y + 11.0), pos2(c.x + 7.0, c.y + 11.0)], Stroke::new(2.0_f32, Color32::WHITE));
                }
                if resp.clicked() && hov {
                    click = Some(HistSel::Day(date));
                    if !in_month {
                        self.hist_month = first_of_month(date);
                    }
                }
            }
        }
        if let Some(c) = click {
            self.hist_sel = c;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
            ui.painter().circle_stroke(r.center(), 7.0, Stroke::new(2.5_f32, ACCENT));
            ui.label(RichText::new("practised").color(Color32::from_gray(170)));
            ui.add_space(10.0);
            ui.label(RichText::new("underlined = today").color(Color32::from_gray(170)));
        });
    }

    fn history_detail(&mut self, ui: &mut Ui) {
        let metric = self.hist_metric;
        match self.hist_sel {
            HistSel::Day(d) => {
                title(ui, &format!("{} {} {} {}", WEEKDAYS[d.weekday().num_days_from_monday() as usize], d.day(), MONTHS[d.month0() as usize], d.year()));
                let recs: Vec<Record> = self.history.on_day(d).into_iter().cloned().collect();
                if recs.is_empty() {
                    ui.label(RichText::new("No practice on this day.").color(Color32::from_gray(150)));
                    return;
                }
                summary_line(ui, &summarize(recs.iter()));
                ui.add_space(8.0);
                let labels: Vec<String> = recs.iter().map(|r| r.local().format("%H:%M").to_string()).collect();
                let values: Vec<f64> = recs
                    .iter()
                    .map(|r| match metric {
                        Metric::Points => r.points as f64,
                        Metric::Accuracy => r.accuracy as f64 * 100.0,
                    })
                    .collect();
                bar_chart(ui, &labels, &values, metric, None);
                ui.add_space(8.0);
                egui::Grid::new("dayruns").striped(true).num_columns(8).spacing(vec2(14.0, 6.0)).show(ui, |ui| {
                    for h in ["Time", "What", "Groove", "Level", "BPM", "Points", "Accuracy", "Hits (perfect / good / miss / extra)"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for r in recs.iter().rev() {
                        ui.label(r.local().format("%H:%M").to_string());
                        ui.label(&r.title);
                        ui.label(&r.groove);
                        ui.label(&r.level);
                        ui.label(format!("{:.0}", r.bpm));
                        ui.label(RichText::new(format!("{}", r.points)).strong().color(ACCENT));
                        ui.label(format!("{:.0}%", r.accuracy * 100.0));
                        ui.label(format!("{} / {} / {} / {}   ({})", r.perfect, r.good, r.miss, r.extra, fmt_time(r.secs as f64)));
                        ui.end_row();
                    }
                });
            }
            HistSel::Week(monday) => {
                let sunday = monday.checked_add_days(Days::new(6)).unwrap_or(monday);
                title(ui, &format!("Week {}  ({} {} - {} {})", monday.iso_week().week(), monday.day(), &MONTHS[monday.month0() as usize][..3], sunday.day(), &MONTHS[sunday.month0() as usize][..3]));
                summary_line(ui, &self.history.summary_between(monday, sunday));
                ui.add_space(8.0);
                let mut labels = Vec::new();
                let mut values = Vec::new();
                for i in 0..7 {
                    let d = monday.checked_add_days(Days::new(i)).unwrap_or(monday);
                    labels.push(format!("{} {}", WEEKDAYS[i as usize], d.day()));
                    values.push(metric_value(&self.history.summary_between(d, d), metric));
                }
                if let Some(i) = bar_chart(ui, &labels, &values, metric, None) {
                    self.hist_sel = HistSel::Day(monday.checked_add_days(Days::new(i as u64)).unwrap_or(monday));
                }
                ui.label(RichText::new(match metric {
                    Metric::Points => "Each bar is the total points of that day. Click a bar to open the day.",
                    Metric::Accuracy => "Each bar is the accuracy of that day. Click a bar to open the day.",
                }).small().color(Color32::from_gray(150)));
            }
            HistSel::Month(first) => {
                let dim = days_in_month(first);
                let last = first.checked_add_days(Days::new(dim as u64 - 1)).unwrap_or(first);
                title(ui, &month_name(first));
                summary_line(ui, &self.history.summary_between(first, last));
                ui.add_space(8.0);
                let mut labels = Vec::new();
                let mut values = Vec::new();
                for i in 0..dim {
                    let d = first.checked_add_days(Days::new(i as u64)).unwrap_or(first);
                    labels.push(format!("{}", d.day()));
                    values.push(metric_value(&self.history.summary_between(d, d), metric));
                }
                if let Some(i) = bar_chart(ui, &labels, &values, metric, None) {
                    self.hist_sel = HistSel::Day(first.checked_add_days(Days::new(i as u64)).unwrap_or(first));
                }
                ui.add_space(8.0);
                // one bar per week of the month as well
                let mut wl = Vec::new();
                let mut wv = Vec::new();
                let mut mondays = Vec::new();
                let mut m = monday_of(first);
                while m <= last {
                    let s = m.max(first);
                    let e = m.checked_add_days(Days::new(6)).unwrap_or(m).min(last);
                    wl.push(format!("W{}", m.iso_week().week()));
                    wv.push(metric_value(&self.history.summary_between(s, e), metric));
                    mondays.push(m);
                    m = m.checked_add_days(Days::new(7)).unwrap_or(last);
                    if mondays.len() > 6 {
                        break;
                    }
                }
                ui.label(RichText::new("By week").strong());
                if let Some(i) = bar_chart(ui, &wl, &wv, metric, None) {
                    self.hist_sel = HistSel::Week(mondays[i]);
                }
                ui.label(RichText::new("Click a bar to open that day or week.").small().color(Color32::from_gray(150)));
            }
        }
    }
}
