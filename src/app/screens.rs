//! The four screens: Pads, Grooves, Song, Play.
use super::*;
use crate::notation::{self, Overlay};
use egui::{pos2, Align2, FontId, Sense, Stroke};

/// (id, name, group)
type GrooveItem = (String, String, String);

fn groove_combo(ui: &mut Ui, salt: &str, value: &mut Option<String>, list: &[GrooveItem], allow_none: bool) -> bool {
    let text = value
        .as_ref()
        .and_then(|id| list.iter().find(|g| &g.0 == id))
        .map(|g| format!("{}  ({})", g.1, g.2))
        .unwrap_or_else(|| "(none)".into());
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt).width(300.0).selected_text(text).show_ui(ui, |ui| {
        if allow_none && ui.selectable_label(value.is_none(), "(none)").clicked() {
            *value = None;
            changed = true;
        }
        let mut last = String::new();
        for (id, name, group) in list {
            if *group != last {
                ui.label(RichText::new(group).strong().color(ACCENT));
                last = group.clone();
            }
            if ui.selectable_label(value.as_ref() == Some(id), format!("    {name}")).clicked() {
                *value = Some(id.clone());
                changed = true;
            }
        }
    });
    changed
}

/// Time signature picker. Returns true when changed.
fn sig_combo(ui: &mut Ui, salt: &str, sig: &mut crate::model::TimeSig) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(salt).width(70.0).selected_text(RichText::new(sig.label()).strong()).show_ui(ui, |ui| {
        for (n, d) in crate::model::TimeSig::COMMON {
            let v = crate::model::TimeSig { num: n, den: d };
            if ui.selectable_label(*sig == v, v.label()).clicked() {
                *sig = v;
                changed = true;
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("other:");
            let mut n = sig.num;
            let mut d = sig.den;
            if ui.add(egui::DragValue::new(&mut n).range(1..=16)).changed() {
                changed = true;
            }
            ui.label("/");
            for v in [2u8, 4, 8, 16] {
                if ui.selectable_label(d == v, format!("{v}")).clicked() {
                    d = v;
                    changed = true;
                }
            }
            if changed {
                *sig = crate::model::TimeSig { num: n, den: d };
            }
        });
    });
    changed
}

fn stats_row(ui: &mut Ui, items: &[(&str, String, Color32)]) {
    let cw = 74.0;
    let (r, _) = ui.allocate_exact_size(vec2(cw * items.len() as f32, 62.0), Sense::hover());
    let p = ui.painter_at(r);
    for (i, (label, value, col)) in items.iter().enumerate() {
        let x = r.left() + cw * (i as f32 + 0.5);
        p.text(pos2(x, r.top() + 20.0), Align2::CENTER_CENTER, value, FontId::proportional(26.0), *col);
        p.text(pos2(x, r.top() + 48.0), Align2::CENTER_CENTER, *label, FontId::proportional(12.0), Color32::from_gray(160));
    }
}

fn legend(ui: &mut Ui, col: Color32, text: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    ui.painter().circle_filled(r.center(), 6.0, col);
    ui.label(RichText::new(text).color(Color32::from_gray(190)));
}

/// Shorten long names for small labels.
fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(max).collect::<String>())
    }
}

fn new_id() -> String {
    format!(
        "g{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    )
}

impl App {
    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("NordDrum").size(22.0).strong().color(ACCENT));
            ui.label(RichText::new("Trainer").size(22.0).color(Color32::from_gray(220)));
            ui.add_space(24.0);
            for (t, name) in [
                (Tab::Pads, "1  Pads"),
                (Tab::Grooves, "2  Grooves"),
                (Tab::Song, "3  Song"),
                (Tab::Play, "4  Play"),
                (Tab::History, "History"),
            ] {
                let sel = self.tab == t;
                let txt = RichText::new(name).size(16.0).color(if sel { Color32::WHITE } else { Color32::from_gray(170) });
                if ui.add(egui::Button::new(txt).selected(sel).min_size(vec2(110.0, 32.0))).clicked() {
                    if self.tab == Tab::Song && t != Tab::Song {
                        self.stop_preview();
                    }
                    self.tab = t;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (col, txt) = if self.midi.connected() {
                    (GREEN, format!("MIDI: {}", self.midi.port_name.clone().unwrap_or_default()))
                } else {
                    (RED, "MIDI: not connected (keys work)".to_string())
                };
                ui.label(RichText::new(txt).color(Color32::from_gray(200)));
                let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 6.0, col);
                if self.screenshot.is_none() {
                    if let Some(e) = &self.engine.error {
                        ui.label(RichText::new(format!("Sound: {e}")).color(RED));
                    }
                }
            });
        });
    }

    // ================= PADS =================
    pub(super) fn ui_pads(&mut self, ui: &mut Ui) {
        ui.heading("Step 1: Connect the Nord Drum and match the pads");
        ui.label("Plug the Nord Drum in through the MIDI interface. The starting setup follows the Nord Drum 3P factory settings (pads 1 to 6 send notes 60, 62, 64, 65, 67, 69) and the kit legend (1 Bass, 2 Snare, 3 Tom 1, 4 Tom 2, 5 Tom 3, 6 Hi-Hat). If your drum is set up differently, press Learn and hit the pad.");
        ui.add_space(8.0);
        card(ui, |ui| {
            title(ui, "MIDI input");
            ui.horizontal(|ui| {
                let cur = self.midi.port_name.clone().unwrap_or_else(|| "(choose an input)".into());
                let mut pick: Option<String> = None;
                egui::ComboBox::from_id_salt("port").width(260.0).selected_text(cur).show_ui(ui, |ui| {
                    for p in &self.midi_ports {
                        if ui.selectable_label(self.midi.port_name.as_ref() == Some(p), p).clicked() {
                            pick = Some(p.clone());
                        }
                    }
                    if self.midi_ports.is_empty() {
                        ui.label("No MIDI inputs found");
                    }
                });
                if let Some(p) = pick {
                    self.midi.connect(&p);
                    self.cfg.midi_port = Some(p);
                    self.dirty = true;
                }
                if ui.button("Refresh").clicked() {
                    self.refresh_ports(true);
                }
                if self.midi.connected() && ui.button("Disconnect").clicked() {
                    self.midi.disconnect();
                }
                if let Some(e) = &self.midi.error {
                    ui.label(RichText::new(e).color(RED));
                }
            });
        });
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            let half = (ui.available_width() - 10.0) / 2.0;
            ui.vertical(|ui| {
                ui.set_width(half);
                self.pads_instruments(ui);
            });
            ui.vertical(|ui| {
                ui.set_width(half);
                self.pads_live(ui);
            });
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            title(ui, "Timing correction");
            ui.label("If your hits are always judged early or late, shift them here (positive = your hits count earlier).");
            if ui.add(egui::Slider::new(&mut self.cfg.latency_ms, -150.0..=150.0).suffix(" ms")).changed() {
                self.dirty = true;
            }
        });
    }

    fn pads_instruments(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            title(ui, "Instruments");
            if let Some(ins) = self.learn {
                egui::Frame::new().fill(Color32::from_rgb(110, 60, 20)).corner_radius(6.0).inner_margin(10.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(format!("Hit the {} pad on your Nord Drum now...", ins.short())).size(18.0).strong().color(Color32::WHITE));
                    if ui.button("Cancel").clicked() {
                        self.learn = None;
                    }
                });
                ui.add_space(6.0);
            }
            egui::Grid::new("pads").num_columns(5).spacing(vec2(14.0, 8.0)).striped(true).show(ui, |ui| {
                ui.label(RichText::new("Instrument").strong());
                ui.label(RichText::new("MIDI note").strong());
                ui.label(RichText::new("Key").strong());
                ui.label("");
                ui.label("");
                ui.end_row();
                for ins in Instr::ALL {
                    let lit = self.instr_flash.get(&ins).map(|t| t.elapsed().as_secs_f32() < 0.2).unwrap_or(false);
                    let (r, _) = ui.allocate_exact_size(vec2(160.0, 22.0), Sense::hover());
                    ui.painter().circle_filled(r.left_center() + vec2(8.0, 0.0), if lit { 8.0 } else { 6.0 }, if lit { Color32::WHITE } else { ins.color() });
                    ui.painter().text(r.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, ins.name(), FontId::proportional(15.0), Color32::from_gray(230));
                    match self.cfg.note_for(ins) {
                        Some(n) => ui.label(format!("{n} ({})", note_name(n))),
                        None => ui.label(RichText::new("not set").color(Color32::from_gray(130))),
                    };
                    ui.label(RichText::new(ins.key_label()).color(Color32::from_gray(150)));
                    let learning = self.learn == Some(ins);
                    if ui.add(egui::Button::new(if learning { "Waiting..." } else { "Learn" }).selected(learning)).clicked() {
                        self.learn = if learning { None } else { Some(ins) };
                    }
                    if ui.add_enabled(self.cfg.note_for(ins).is_some(), egui::Button::new("Clear")).clicked() {
                        self.cfg.unassign(ins);
                        self.dirty = true;
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            if ui.button("Reset to factory setup").clicked() {
                self.cfg.pad_map = Config::default().pad_map;
                self.dirty = true;
            }
            ui.add_space(4.0);
            ui.label(RichText::new("No drum at hand? The keys shown above stand in for the pads.").color(Color32::from_gray(150)));
        });
    }

    fn pads_live(&mut self, ui: &mut Ui) {
        card(ui, |ui| {
            title(ui, "Live pads - hit a pad and watch it light up");
            let mut notes: Vec<u8> = FACTORY_NOTES.to_vec();
            for (_, n) in &self.cfg.pad_map {
                if !notes.contains(n) {
                    notes.push(*n);
                }
            }
            let size = 74.0;
            ui.horizontal_wrapped(|ui| {
                for (i, n) in notes.iter().enumerate() {
                    let (r, _) = ui.allocate_exact_size(vec2(size + 20.0, size + 34.0), Sense::hover());
                    let p = ui.painter();
                    let c = pos2(r.center().x, r.top() + size / 2.0 + 2.0);
                    let age = self.note_flash.get(n).map(|t| t.elapsed().as_secs_f32()).unwrap_or(9.0);
                    let glow = (1.0 - age / 0.35).clamp(0.0, 1.0);
                    let ins = self.cfg.instr_for_note(*n);
                    let base = ins.map(|i| i.color()).unwrap_or(Color32::from_gray(90));
                    p.circle_filled(c, size / 2.0, Color32::from_gray(50));
                    p.circle_filled(c, size / 2.0 - 5.0, base.gamma_multiply(0.35 + 0.65 * glow));
                    p.circle_stroke(c, size / 2.0, Stroke::new(2.0 + 3.0 * glow, if glow > 0.0 { Color32::WHITE } else { Color32::from_gray(80) }));
                    let label = if i < 6 { format!("Pad {}", i + 1) } else { "Other".into() };
                    p.text(c - vec2(0.0, 9.0), Align2::CENTER_CENTER, label, FontId::proportional(13.0), Color32::WHITE);
                    p.text(c + vec2(0.0, 9.0), Align2::CENTER_CENTER, format!("note {n}"), FontId::proportional(11.0), Color32::from_gray(235));
                    p.text(pos2(c.x, r.bottom() - 12.0), Align2::CENTER_CENTER, ins.map(|i| i.short()).unwrap_or("-"), FontId::proportional(14.0), Color32::from_gray(230));
                }
            });
            ui.add_space(6.0);
            title(ui, "Incoming MIDI");
            if self.midi_log.is_empty() {
                ui.label(RichText::new("Nothing received yet. Hit a pad on the Nord Drum.").color(Color32::from_gray(140)));
            }
            for l in &self.midi_log {
                ui.label(RichText::new(l).monospace());
            }
        });
    }

    // ================= GROOVES =================
    pub(super) fn ui_grooves(&mut self, ui: &mut Ui) {
        ui.heading("Step 2: Choose or write a groove");
        ui.label("Grooves are kept in groups. The built-in groups come from your practice sheets (bass drum grid, first fills, snare drum variations, kick and snare combinations, combo fills). Use the arrows next to \"Groove groups\" to open or close all groups at once. Make a copy to change one, or start a new groove or group. Click a cell to add or remove a note. Save a single groove or a whole group to a file, and load it again with Load.");
        ui.add_space(8.0);
        let all = self.all_grooves();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(250.0);
                card(ui, |ui| {
                    // headline with "open all" / "close all" on the right
                    let mut set_open: Option<bool> = None;
                    ui.horizontal(|ui| {
                        title(ui, "Groove groups");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let b = |s: &str| egui::Button::new(RichText::new(s).size(15.0)).min_size(vec2(28.0, 24.0));
                            if ui.add(b("\u{23F5}")).on_hover_text("Close all groups").clicked() {
                                set_open = Some(false);
                            }
                            if ui.add(b("\u{23F7}")).on_hover_text("Open all groups").clicked() {
                                set_open = Some(true);
                            }
                        });
                    });
                    let groups = crate::model::group_order(&all);
                    let mut save_group: Option<String> = None;
                    for grp in &groups {
                        let members: Vec<&Groove> = all.iter().filter(|g| g.group_name() == grp).collect();
                        egui::CollapsingHeader::new(RichText::new(format!("{grp}  ({})", members.len())).strong())
                            .id_salt(format!("grp_{grp}"))
                            .default_open(true)
                            .open(set_open)
                            .show(ui, |ui| {
                                for g in &members {
                                    let tied = self.songs_for_groove(&g.id);
                                    ui.horizontal(|ui| {
                                        if ui.selectable_label(self.sel_groove == g.id, &g.name).clicked() {
                                            self.sel_groove = g.id.clone();
                                            self.groove_msg = None;
                                            self.follow_groove_song(&g.id);
                                        }
                                        if let Some((f, d)) = tied.first() {
                                            ui.label(RichText::new(format!("{} ({})", short(&song_title(f), 16), d.name())).small().color(Color32::from_gray(140)))
                                                .on_hover_text("Tied to this song");
                                        }
                                    });
                                }
                                if ui.small_button("Save group...").clicked() {
                                    save_group = Some(grp.clone());
                                }
                            });
                    }
                    if let Some(grp) = save_group {
                        let grooves: Vec<Groove> = all.iter().filter(|g| g.group_name() == grp).cloned().collect();
                        self.save_grooves(grooves, Some(grp.clone()), &grp);
                    }
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        let cur_group = all
                            .iter()
                            .find(|g| g.id == self.sel_groove && !g.builtin)
                            .map(|g| g.group.clone())
                            .unwrap_or_default();
                        if ui.button("New groove").on_hover_text("A new 2-bar groove in the selected group").clicked() {
                            let id = new_id();
                            self.cfg.grooves.push(Groove {
                                id: id.clone(),
                                name: format!("My groove {}", self.cfg.grooves.len() + 1),
                                group: cur_group,
                                builtin: false,
                                sig: crate::model::TimeSig::default(),
                                steps_per_bar: 8,
                                bars: 2,
                                hits: (0..16).map(|s| (Instr::HiHat, s)).collect(),
                                sticking: Vec::new(),
                            });
                            self.sel_groove = id;
                            self.dirty = true;
                        }
                        if ui.button("New group").clicked() {
                            let n = (1..).find(|i| !groups.contains(&format!("New group {i}"))).unwrap_or(1);
                            let id = new_id();
                            self.cfg.grooves.push(Groove {
                                id: id.clone(),
                                name: "Groove 1".into(),
                                group: format!("New group {n}"),
                                builtin: false,
                                sig: crate::model::TimeSig::default(),
                                steps_per_bar: 8,
                                bars: 1,
                                hits: (0..8).map(|s| (Instr::HiHat, s)).collect(),
                                sticking: Vec::new(),
                            });
                            self.sel_groove = id;
                            self.dirty = true;
                        }
                        if ui.button("Load...").on_hover_text("Load a saved groove or a whole group").clicked() {
                            self.load_grooves();
                        }
                    });
                    if let Some(m) = &self.groove_msg {
                        ui.label(RichText::new(m).color(YELLOW));
                    }
                });
            });
            ui.vertical(|ui| self.groove_editor(ui, &all));
        });
    }

    fn groove_editor(&mut self, ui: &mut Ui, all: &[Groove]) {
        let Some(g) = all.iter().find(|g| g.id == self.sel_groove).cloned() else {
            ui.label("Choose a groove on the left.");
            return;
        };
        let w = ui.available_width();
        card(ui, |ui| {
            if g.builtin {
                ui.horizontal(|ui| {
                    title(ui, &g.name);
                    ui.label(RichText::new(format!("{}  - {}  - from the sheet, read only", g.group_name(), g.sig.label())).color(Color32::from_gray(150)));
                    if ui.button("Make an editable copy").clicked() {
                        let mut c = g.clone();
                        c.id = new_id();
                        c.name = format!("{} (copy)", g.name);
                        c.group = String::new();
                        c.builtin = false;
                        self.sel_groove = c.id.clone();
                        self.cfg.grooves.push(c);
                        self.dirty = true;
                    }
                });
            } else if let Some(ed) = self.cfg.grooves.iter_mut().find(|x| x.id == g.id) {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Name");
                    if ui.add(egui::TextEdit::singleline(&mut ed.name).desired_width(220.0)).changed() {
                        self.dirty = true;
                    }
                    ui.add_space(10.0);
                    ui.label("Group");
                    if ui.add(egui::TextEdit::singleline(&mut ed.group).desired_width(180.0).hint_text(crate::model::NO_GROUP)).changed() {
                        self.dirty = true;
                    }
                    let groups = crate::model::group_order(all);
                    egui::ComboBox::from_id_salt("pickgroup").width(24.0).selected_text("").show_ui(ui, |ui| {
                        for grp in groups.iter().filter(|x| !crate::model::is_builtin_group(x)) {
                            if ui.selectable_label(ed.group_name() == grp, grp).clicked() {
                                ed.group = if grp == crate::model::NO_GROUP { String::new() } else { grp.clone() };
                                self.dirty = true;
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.label("Bars");
                    if ui.add_enabled(ed.bars > 1, egui::Button::new(" - ")).clicked() {
                        let b = ed.bars - 1;
                        ed.set_bars(b);
                        self.dirty = true;
                    }
                    ui.label(RichText::new(format!("{}", ed.bars)).strong());
                    if ui.add_enabled(ed.bars < 8, egui::Button::new(" + ")).clicked() {
                        let b = ed.bars + 1;
                        ed.set_bars(b);
                        self.dirty = true;
                    }
                    ui.add_space(10.0);
                    ui.label("Time");
                    let mut sig = ed.sig;
                    if sig_combo(ui, "groovesig", &mut sig) {
                        ed.set_sig(sig);
                        self.dirty = true;
                    }
                    ui.add_space(10.0);
                    ui.label("Notes");
                    for (n, l) in [(8u8, "8ths"), (16, "16ths")] {
                        if n < ed.sig.den {
                            continue;
                        }
                        if ui.selectable_label(ed.grid_note() == n, l).clicked() {
                            ed.set_grid_note(n);
                            self.dirty = true;
                        }
                    }
                    ui.add_space(10.0);
                    if ui.button("Clear all").clicked() {
                        ed.hits.clear();
                        self.dirty = true;
                    }
                });
            }
        });
        ui.add_space(8.0);
        let g = self.cfg.grooves.iter().find(|x| x.id == g.id).cloned().unwrap_or(g);
        card(ui, |ui| {
            let w = (w - 24.0).max(400.0);
            if ui
                .checkbox(&mut self.cfg.show_hands, "Show right / left hand under the notes")
                .on_hover_text("For your own grooves, click the Hand row to set R, L or nothing")
                .changed()
            {
                self.dirty = true;
            }
            let hands = self.cfg.show_hands;
            self.listen_row(ui, &g);
            let pos = if self.groove_play.as_ref().map(|p| p.id == g.id).unwrap_or(false) { self.groove_play_pos() } else { None };
            if pos.is_some() {
                ui.ctx().request_repaint();
            }
            let cur = pos.map(|(p, _)| p.floor() as usize);
            let lit = move |_: Instr, step: usize| if Some(step) == cur { Some(ACCENT) } else { None };
            let ov = Overlay { playhead: pos.map(|(p, _)| p), note_color: &lit, extras: &[], hands };
            notation::staff(ui, &g, w, 160.0, &ov);
            ui.add_space(10.0);
            let rows: Vec<Instr> = if g.builtin { g.used_instruments() } else { Instr::ALL.to_vec() };
            if let Some(click) = notation::grid(ui, &g, &rows, w, 34.0, !g.builtin, &ov) {
                if let Some(ed) = self.cfg.grooves.iter_mut().find(|x| x.id == g.id) {
                    match click {
                        notation::GridClick::Note(ins, step) => ed.toggle(ins, step),
                        notation::GridClick::Hand(step) => ed.cycle_hand(step),
                    }
                    self.dirty = true;
                }
            }
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(f) = self.song_file.clone() {
                if self.cfg.song(&f).is_some() {
                    if let Some(ss) = self.cfg.song(&f) {
                        if ss.sig != g.sig {
                            ui.label(RichText::new(format!("(song is {}, groove is {})", ss.sig.label(), g.sig.label())).color(YELLOW));
                        }
                    }
                    ui.label(format!("Use for \"{}\" as:", song_title(&f)));
                    for d in Difficulty::ALL {
                        let active = self.cfg.song(&f).map(|s| s.slot(d).as_deref() == Some(g.id.as_str())).unwrap_or(false);
                        if ui.add(egui::Button::new(d.name()).selected(active)).clicked() {
                            if let Some(s) = self.cfg.song_mut(&f) {
                                *s.slot_mut(d) = Some(g.id.clone());
                                self.dirty = true;
                            }
                        }
                    }
                    ui.add_space(10.0);
                }
            }
            let dry = self.cfg.dry_groove.as_deref() == Some(g.id.as_str());
            if ui.add(egui::Button::new("Use for dry practice").selected(dry)).clicked() {
                self.cfg.dry_groove = Some(g.id.clone());
                self.dirty = true;
            }
            ui.add_space(10.0);
            if ui.button("Save groove...").clicked() {
                self.save_grooves(vec![g.clone()], None, &g.name);
            }
            if !g.builtin {
                ui.add_space(20.0);
                if ui.button(RichText::new("Delete groove").color(RED)).clicked() {
                    self.cfg.grooves.retain(|x| x.id != g.id);
                    self.sel_groove = "ex1".into();
                    self.dirty = true;
                }
            }
        });
    }

    // ================= SONG =================
    pub(super) fn ui_song(&mut self, ui: &mut Ui) {
        ui.heading("Step 3: Pick a song and match the tempo");
        ui.label("The tempo (BPM) and the first beat are found automatically when a song loads. Listen with the click and correct them if needed: tap along on any pad, or nudge the numbers.");
        ui.add_space(8.0);
        let list = self.groove_list();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(320.0);
                card(ui, |ui| {
                    title(ui, "Music folder");
                    ui.label(RichText::new(&self.cfg.music_dir).small().color(Color32::from_gray(160)));
                    ui.horizontal(|ui| {
                        if ui.button("Choose folder...").clicked() {
                            if let Some(d) = rfd::FileDialog::new().set_directory(&self.cfg.music_dir).pick_folder() {
                                self.cfg.music_dir = d.to_string_lossy().to_string();
                                self.dirty = true;
                                self.scan_music();
                            }
                        }
                        if ui.button("Rescan").clicked() {
                            self.scan_music();
                        }
                    });
                    ui.add_space(6.0);
                    let mut pick = None;
                    egui::ScrollArea::vertical().max_height(470.0).id_salt("songs").show(ui, |ui| {
                        for f in &self.music_files {
                            let has = self.cfg.song(f).is_some();
                            let sel = self.song_file.as_ref() == Some(f);
                            let txt = RichText::new(format!("{}{}", song_title(f), if has { "  *" } else { "" }));
                            if ui.selectable_label(sel, txt).clicked() && !sel {
                                pick = Some(f.clone());
                            }
                        }
                        if self.music_files.is_empty() {
                            ui.label("No MP3 files in this folder.");
                        }
                    });
                    ui.label(RichText::new("* = song already set up").small().color(Color32::from_gray(140)));
                    if let Some(f) = pick {
                        self.load_song(f);
                    }
                });
            });
            ui.vertical(|ui| self.ui_song_detail(ui, &list));
        });
    }

    fn ui_song_detail(&mut self, ui: &mut Ui, list: &[GrooveItem]) {
        let Some(file) = self.song_file.clone() else {
            card(ui, |ui| {
                ui.label("Choose a song on the left.");
            });
            return;
        };
        card(ui, |ui| {
            title(ui, &song_title(&file));
            if self.loading.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading the song and listening for the beat...");
                });
            }
            if let Some(e) = &self.song_error {
                ui.label(RichText::new(e).color(RED));
            }
            if let (Some(d), Some(song)) = (&self.detected, &self.song) {
                ui.label(
                    RichText::new(format!(
                        "Length {}   Detected: {:.1} BPM, first beat at {:.2} s (certainty {:.0}%)",
                        fmt_time(song.duration()),
                        d.bpm,
                        d.first_beat,
                        d.confidence * 100.0
                    ))
                    .color(Color32::from_gray(170)),
                );
            }
        });
        let Some(mut setup) = self.cfg.song(&file).cloned() else { return };
        let before = format!("{:?}", setup);
        ui.add_space(8.0);
        card(ui, |ui| {
            title(ui, "Tempo and start");
            ui.horizontal_wrapped(|ui| {
                ui.label("BPM");
                ui.add(egui::DragValue::new(&mut setup.bpm).speed(0.01).range(40.0..=240.0).fixed_decimals(2));
                for (l, d) in [("-1", -1.0), ("-0.1", -0.1), ("-0.01", -0.01), ("+0.01", 0.01), ("+0.1", 0.1), ("+1", 1.0)] {
                    if ui.small_button(l).clicked() {
                        setup.bpm = ((setup.bpm + d) * 100.0).round() / 100.0;
                        setup.bpm = setup.bpm.clamp(40.0, 240.0);
                    }
                }
                if ui.small_button("x2").clicked() {
                    setup.bpm = (setup.bpm * 2.0).min(240.0);
                }
                if ui.small_button("/2").clicked() {
                    setup.bpm = (setup.bpm / 2.0).max(40.0);
                }
                if let Some(d) = &self.detected {
                    if ui.button("Use detected").clicked() {
                        setup.bpm = d.bpm;
                        setup.offset = d.first_beat;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Time signature");
                sig_combo(ui, "songsig", &mut setup.sig);
                ui.label(RichText::new("most songs are 4/4; the tempo counts the bottom note").small().color(Color32::from_gray(150)));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Groove starts at");
                ui.add(egui::DragValue::new(&mut setup.offset).speed(0.005).range(0.0..=600.0).fixed_decimals(3).suffix(" s"));
                let beat = 60.0 / setup.bpm;
                let bar = beat * setup.sig.beats() as f32;
                for (l, d) in [("-1 bar", -bar), ("-1 beat", -beat), ("-10 ms", -0.01), ("+10 ms", 0.01), ("+1 beat", beat), ("+1 bar", bar)] {
                    if ui.small_button(l).clicked() {
                        setup.offset = (setup.offset + d).max(0.0);
                    }
                }
                if self.preview && ui.button(RichText::new("Bar 1 is NOW").strong()).clicked() {
                    setup.offset = (self.engine.time() - self.cfg.latency_ms as f64 / 1000.0).max(0.0) as f32;
                }
            });
            ui.horizontal_wrapped(|ui| {
                let tb = self.tap_bpm();
                ui.label(format!(
                    "Tap tempo (hit any pad or press Tap): {}",
                    tb.map(|b| format!("{b:.1} BPM from {} taps", self.taps.len())).unwrap_or_else(|| "tap at least 4 times".into())
                ));
                if ui.button("Tap").clicked() {
                    let t = if self.preview { self.engine.time() } else { secs_since_start(Instant::now()) };
                    self.add_tap(t);
                }
                if let Some(b) = tb {
                    if ui.button("Use tapped tempo").clicked() {
                        setup.bpm = (b * 10.0).round() as f32 / 10.0;
                    }
                }
            });
        });
        ui.add_space(8.0);
        card(ui, |ui| {
            title(ui, "Listen and check");
            ui.horizontal_wrapped(|ui| {
                let can = self.song.is_some();
                if !self.preview {
                    if ui.add_enabled(can, egui::Button::new(RichText::new("Play with click").size(16.0))).clicked() {
                        self.engine.set_beats_per_bar(setup.sig.beats());
                        self.engine.start(self.preview_pos, setup.bpm as f64, setup.offset as f64, true, self.click_on);
                        self.preview = true;
                        self.taps.clear();
                    }
                } else if ui.button(RichText::new("Pause").size(16.0)).clicked() {
                    self.stop_preview();
                }
                if ui.add_enabled(can, egui::Button::new("Jump to groove start")).clicked() {
                    let t = (setup.offset as f64 - 2.0 * 60.0 / setup.bpm as f64).max(0.0);
                    self.preview_pos = t;
                    if self.preview {
                        self.engine.seek(t);
                    }
                }
                ui.checkbox(&mut self.click_on, "Click");
                ui.label("Song volume");
                if ui.add(egui::Slider::new(&mut self.cfg.song_volume, 0.0..=1.0).show_value(false)).changed() {
                    self.dirty = true;
                }
                ui.label("Click volume");
                if ui.add(egui::Slider::new(&mut self.cfg.click_volume, 0.0..=1.0).show_value(false)).changed() {
                    self.dirty = true;
                }
            });
            if let Some(song) = self.song.clone() {
                self.song_waves(ui, &song, &setup);
            }
        });
        ui.add_space(8.0);
        card(ui, |ui| self.tempo_learn_panel(ui));
        ui.add_space(8.0);
        card(ui, |ui| {
            title(ui, "Grooves for this song");
            egui::Grid::new("slots").num_columns(2).spacing(vec2(14.0, 8.0)).show(ui, |ui| {
                for d in Difficulty::ALL {
                    ui.label(RichText::new(d.name()).strong());
                    groove_combo(ui, &format!("slot{}", d.name()), setup.slot_mut(d), list, d != Difficulty::Easy);
                    ui.end_row();
                }
            });
        });
        if format!("{:?}", setup) != before {
            if let Some(s) = self.cfg.song_mut(&file) {
                *s = setup;
            }
            self.dirty = true;
        }
    }

    fn song_waves(&mut self, ui: &mut Ui, song: &Song, setup: &SongSetup) {
        let now = if self.preview { self.engine.time() } else { self.preview_pos };
        ui.label(format!("{} / {}", fmt_time(now), fmt_time(song.duration())));
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 64.0), Sense::click_and_drag());
        let p = ui.painter_at(r);
        p.rect_filled(r, 4.0, Color32::from_rgb(22, 24, 29));
        let dur = song.duration();
        let n = self.peaks.len().max(1);
        for (i, v) in self.peaks.iter().enumerate() {
            let x = r.left() + i as f32 / n as f32 * w;
            let h = v * r.height() * 0.48;
            p.line_segment([pos2(x, r.center().y - h), pos2(x, r.center().y + h)], Stroke::new(1.0_f32, Color32::from_rgb(90, 110, 140)));
        }
        let xo = r.left() + (setup.offset as f64 / dur) as f32 * w;
        p.line_segment([pos2(xo, r.top()), pos2(xo, r.bottom())], Stroke::new(2.0_f32, ACCENT));
        let xp = r.left() + (now / dur) as f32 * w;
        p.line_segment([pos2(xp, r.top()), pos2(xp, r.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.clicked() || resp.dragged() {
                let t = ((pos.x - r.left()) / w).clamp(0.0, 1.0) as f64 * dur;
                self.preview_pos = t;
                if self.preview {
                    self.engine.seek(t);
                }
            }
        }
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(vec2(w, 90.0), Sense::hover());
        let p = ui.painter_at(r);
        p.rect_filled(r, 4.0, Color32::from_rgb(22, 24, 29));
        let span = 6.0;
        let t0 = now - span / 2.0;
        let cols = w as usize;
        for c in 0..cols {
            let ta = t0 + c as f64 / cols as f64 * span;
            let tb = t0 + (c + 1) as f64 / cols as f64 * span;
            if ta < 0.0 || tb > dur {
                continue;
            }
            let a = (ta * song.rate as f64) as usize;
            let b = ((tb * song.rate as f64) as usize).min(song.frames());
            let mut m = 0.0f32;
            let mut i = a;
            while i < b {
                m = m.max(song.samples[i * 2].abs());
                i += 3;
            }
            let x = r.left() + c as f32;
            let h = m * r.height() * 0.48;
            p.line_segment([pos2(x, r.center().y - h), pos2(x, r.center().y + h)], Stroke::new(1.0_f32, Color32::from_rgb(110, 130, 165)));
        }
        let beat = 60.0 / setup.bpm as f64;
        let k0 = ((t0 - setup.offset as f64) / beat).floor() as i64;
        for k in k0..k0 + (span / beat) as i64 + 2 {
            let tb = setup.offset as f64 + k as f64 * beat;
            let x = r.left() + ((tb - t0) / span) as f32 * w;
            if x < r.left() || x > r.right() {
                continue;
            }
            let bpb = setup.sig.beats() as i64;
            let down = k.rem_euclid(bpb) == 0;
            let col = if k == 0 { ACCENT } else if down { Color32::from_rgb(230, 200, 120) } else { Color32::from_gray(110) };
            p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(if down { 2.0 } else { 1.0_f32 }, col));
            if down && k >= 0 {
                p.text(pos2(x + 3.0, r.top() + 2.0), Align2::LEFT_TOP, format!("bar {}", k / bpb + 1), FontId::proportional(11.0), col);
            }
        }
        if self.preview {
            for tap in &self.taps {
                let x = r.left() + ((tap - t0) / span) as f32 * w;
                if x >= r.left() && x <= r.right() {
                    p.circle_filled(pos2(x, r.bottom() - 8.0), 4.0, GREEN);
                }
            }
        }
        p.line_segment([pos2(r.center().x, r.top()), pos2(r.center().x, r.bottom())], Stroke::new(2.0_f32, Color32::WHITE));
        ui.label(
            RichText::new("Yellow lines = bar starts, grey = beats, orange = where the groove starts, green dots = your taps. The lines should sit on the drum hits of the song.")
                .small()
                .color(Color32::from_gray(150)),
        );
    }

    // ================= PLAY =================
    pub(super) fn ui_play(&mut self, ui: &mut Ui) {
        let list = self.groove_list();
        let busy = matches!(self.run, Run::Running | Run::Armed);
        card(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Practise").strong());
                    ui.selectable_value(&mut self.mode, PlayMode::Song, "With a song");
                    ui.selectable_value(&mut self.mode, PlayMode::Dry, "Dry (metronome only)");
                    ui.add_space(20.0);
                    ui.label(RichText::new("Level").strong());
                    for d in Difficulty::ALL {
                        ui.selectable_value(&mut self.difficulty, d, d.name());
                    }
                });
                ui.horizontal_wrapped(|ui| match self.mode {
                    PlayMode::Song => {
                        let name = self.song_file.as_deref().map(song_title).unwrap_or_else(|| "no song chosen (see step 3)".into());
                        ui.label(RichText::new(format!("Song: {name}")).color(Color32::from_gray(220)));
                        ui.add_space(10.0);
                        ui.label(format!("Groove ({})", self.difficulty.name()));
                        let current = self.play_groove();
                        let mut pick: Option<String> = None;
                        egui::ComboBox::from_id_salt("playgroove").width(300.0).selected_text(current.full_name()).show_ui(ui, |ui| {
                            let mut last = String::new();
                            for (id, name, group) in &list {
                                if *group != last {
                                    ui.label(RichText::new(group).strong().color(ACCENT));
                                    last = group.clone();
                                }
                                let tied = self.songs_for_groove(id);
                                let other = tied.iter().find(|(f, _)| Some(f) != self.song_file.as_ref());
                                let here = tied.iter().any(|(f, _)| Some(f) == self.song_file.as_ref());
                                let label = match (here, other) {
                                    (false, Some((f, d))) => format!("    {name}   -> {} ({})", short(&song_title(f), 28), d.name()),
                                    _ => format!("    {name}"),
                                };
                                if ui.selectable_label(*id == current.id, label).clicked() {
                                    pick = Some(id.clone());
                                }
                            }
                        });
                        if let Some(id) = pick {
                            self.choose_play_groove(id);
                        }
                        ui.add_space(10.0);
                        ui.checkbox(&mut self.song_on, "Hear the song");
                        ui.checkbox(&mut self.click_on, "Hear the click");
                    }
                    PlayMode::Dry => {
                        ui.label("Groove");
                        let mut g = self.cfg.dry_groove.clone();
                        if groove_combo(ui, "drygroove", &mut g, &list, false) {
                            self.cfg.dry_groove = g;
                            self.dirty = true;
                        }
                        ui.add_space(10.0);
                        ui.checkbox(&mut self.click_on, "Hear the click");
                    }
                });
            });
            if self.mode == PlayMode::Song {
                if let Some(m) = &self.play_msg {
                    ui.label(RichText::new(m).color(YELLOW));
                }
            }
            ui.add_space(4.0);
            self.timer_buttons(ui);
            if self.mode == PlayMode::Dry && self.run != Run::Armed {
                ui.add_space(4.0);
                self.dry_bpm_control(ui);
            }
            if self.mode == PlayMode::Song && self.run != Run::Armed {
                ui.add_space(4.0);
                self.song_tune_bar(ui);
                if (self.learn_open || self.learn_tempo.running) && self.run != Run::Running {
                    ui.add_space(4.0);
                    self.tempo_learn_panel(ui);
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let ready = self.mode == PlayMode::Dry || (self.song.is_some() && self.setup().is_some());
                match self.run {
                    Run::Idle | Run::Finished => {
                        let b = egui::Button::new(RichText::new("Get ready").size(18.0).strong().color(Color32::WHITE))
                            .fill(Color32::from_rgb(170, 90, 30))
                            .min_size(vec2(160.0, 38.0));
                        if ui.add_enabled(ready, b).clicked() {
                            self.arm();
                        }
                        if !ready {
                            let msg = if self.loading.is_some() { "Loading the song..." } else { "Choose a song in step 3 first, or practise dry." };
                            ui.label(RichText::new(msg).color(YELLOW));
                        } else {
                            ui.label(RichText::new("Then hit any pad on the drum to start.").color(Color32::from_gray(170)));
                        }
                    }
                    Run::Armed => {
                        ui.label(RichText::new("Hit any pad to start!").size(22.0).strong().color(ACCENT));
                        if ui.button("Start now").clicked() {
                            self.start_run();
                        }
                        if ui.button("Cancel").clicked() {
                            self.run = Run::Idle;
                        }
                    }
                    Run::Running => {
                        let b = egui::Button::new(RichText::new("Stop").size(18.0).strong()).min_size(vec2(120.0, 38.0));
                        if ui.add(b).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            self.stop_run();
                        }
                        if self.mode == PlayMode::Song {
                            ui.checkbox(&mut self.song_on, "Hear the song");
                        }
                        ui.checkbox(&mut self.click_on, "Hear the click");
                    }
                }
            });
        });
        ui.add_space(8.0);

        if self.run == Run::Finished {
            self.ui_results(ui);
            ui.add_space(8.0);
        }

        let t = self.engine.time();
        let running = self.run == Run::Running;
        let live = self.session.as_ref().filter(|_| running);
        let groove = live.map(|s| s.groove.clone()).unwrap_or_else(|| self.play_groove());
        let bpm = match live {
            Some(s) => s.bpm,
            None => match self.mode {
                PlayMode::Song => self.setup().map(|s| s.bpm as f64).unwrap_or(100.0),
                PlayMode::Dry => self.cfg.dry_bpm as f64,
            },
        };

        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    let speed = live.map(|s| s.speed).unwrap_or_else(|| self.play_speed());
                    let shown = bpm * speed;
                    let slowed = (speed - 1.0).abs() > 1e-3;
                    let txt = if self.mode == PlayMode::Dry { format!("{shown:.0}") } else if slowed { format!("{shown:.1}") } else { format!("{shown:.2}") };
                    ui.label(RichText::new(txt).size(40.0).strong().color(if slowed { Color32::from_rgb(120, 200, 255) } else { Color32::WHITE }));
                    let sub = if slowed { format!("BPM - slowed to {:.0} % (song {bpm:.2})", speed * 100.0) } else { "BPM".to_string() };
                    ui.label(RichText::new(sub).color(Color32::from_gray(160)));
                });
                ui.add_space(20.0);
                let (r, _) = ui.allocate_exact_size(vec2(260.0, 70.0), Sense::hover());
                let p = ui.painter_at(r);
                let mut beat_idx: Option<i64> = None;
                let mut flash = 0.0f32;
                let mut count_in = false;
                let mut counting: Option<i64> = None;
                if let Some(s) = live {
                    let bf = (t - s.origin) / s.beat;
                    beat_idx = Some(bf.floor() as i64);
                    flash = (1.0 - bf.rem_euclid(1.0) as f32 / 0.3).clamp(0.0, 1.0);
                    count_in = t < s.origin;
                    if t < s.count_end {
                        let k = ((t - s.count_start) / s.beat).floor() as i64;
                        counting = Some(k.max(0));
                        beat_idx = Some(k.max(0));
                    }
                }
                let nb = match self.mode {
                    PlayMode::Song => self.setup().map(|s| s.sig.beats()).unwrap_or(4),
                    PlayMode::Dry => groove.sig.beats(),
                } as i64;
                let gap = (256.0 / nb as f32).min(64.0);
                let rad = (gap * 0.32).min(20.0);
                for i in 0..nb {
                    let c = pos2(r.left() + gap * 0.5 + i as f32 * gap, r.center().y - 6.0);
                    let on = beat_idx.map(|b| b.rem_euclid(nb) == i).unwrap_or(false);
                    let base = if i == 0 { ACCENT } else { Color32::from_rgb(90, 150, 230) };
                    let col = if on { base.gamma_multiply(0.45 + 0.55 * flash) } else { Color32::from_gray(55) };
                    p.circle_filled(c, if on { rad * 1.1 + 4.0 * flash } else { rad }, col);
                    p.text(c, Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(18.0), Color32::WHITE);
                }
                if let Some(k) = counting {
                    p.text(pos2(r.center().x, r.bottom()), Align2::CENTER_BOTTOM, format!("count-in {} of {}", k + 1, nb), FontId::proportional(13.0), YELLOW);
                } else if count_in {
                    p.text(pos2(r.center().x, r.bottom()), Align2::CENTER_BOTTOM, "get ready - groove starts soon", FontId::proportional(12.0), YELLOW);
                }
                ui.add_space(20.0);
                ui.vertical(|ui| {
                    if let Some(s) = live {
                        ui.label(RichText::new(&s.title).strong());
                        let el = (t - s.start).max(0.0);
                        let total = (s.end_t - s.start).max(0.0);
                        if total.is_finite() {
                            ui.label(format!("{}  /  {}   (left {})", fmt_time(el.min(total)), fmt_time(total), fmt_time((total - el).max(0.0))));
                            let frac = if total > 0.0 { (el / total).clamp(0.0, 1.0) } else { 0.0 };
                            ui.add(egui::ProgressBar::new(frac as f32).desired_width(240.0));
                        } else {
                            ui.label(format!("{}  /  \u{221E}", fmt_time(el)));
                            let silent = if t > s.origin { t - s.last_hit.max(s.origin) } else { 0.0 };
                            let left = (2.0 * s.bar_len() - silent).max(0.0);
                            if silent > s.bar_len() {
                                ui.label(RichText::new(format!("No hits - stopping in {left:.1} s")).color(YELLOW));
                            } else {
                                ui.label(RichText::new("Stops by itself after two silent bars").small().color(Color32::from_gray(150)));
                            }
                        }
                    } else {
                        ui.label(RichText::new(&groove.name).strong());
                        ui.label(RichText::new(format!("{} bar(s), level {}", groove.bars, self.difficulty.name())).color(Color32::from_gray(160)));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (pts, st, ex, mi, go, pe) = self
                        .session
                        .as_ref()
                        .map(|s| (s.points, s.streak, s.extra, s.miss, s.good, s.perfect))
                        .unwrap_or_default();
                    stats_row(
                        ui,
                        &[
                            ("Perfect", format!("{pe}"), GREEN),
                            ("Good", format!("{go}"), YELLOW),
                            ("Miss", format!("{mi}"), RED),
                            ("Extra", format!("{ex}"), RED),
                            ("Streak", format!("{st}"), ACCENT),
                            ("Points", format!("{pts}"), Color32::WHITE),
                        ],
                    );
                });
            });
            match self.session.as_ref().and_then(|s| s.last_msg.clone()) {
                Some((at, msg, col)) if running => {
                    let a = (1.0 - at.elapsed().as_secs_f32() / 1.5).clamp(0.3, 1.0);
                    ui.label(RichText::new(msg).size(20.0).strong().color(col.gamma_multiply(a)));
                }
                _ => {
                    let hint = match self.run {
                        Run::Armed => "Waiting for your first hit...",
                        Run::Running => " ",
                        _ => "Follow the orange line and play the notes as it passes them.",
                    };
                    ui.label(RichText::new(hint).size(18.0).color(Color32::from_gray(150)));
                }
            }
        });
        ui.add_space(8.0);

        let w = ui.available_width() - 24.0;
        let mut judged: HashMap<(Instr, usize), Color32> = HashMap::new();
        let mut extras: Vec<(f64, Instr)> = Vec::new();
        let mut playhead = None;
        if let Some(s) = live {
            let lp = s.loop_index(t);
            if t >= s.origin {
                playhead = Some(((t - s.origin) - lp as f64 * s.loop_len) / s.step_dur);
            }
            for e in s.expected.iter().filter(|e| e.lp == lp) {
                if let Some(j) = e.judge {
                    let c = match j {
                        Judge::Perfect => GREEN,
                        Judge::Good => YELLOW,
                        Judge::Miss => RED,
                    };
                    judged.insert((e.instr, e.step), c);
                }
            }
            for &(te, ins) in &s.extras {
                let rel = te - s.origin - lp as f64 * s.loop_len;
                if rel >= -s.step_dur * 0.5 && rel < s.loop_len {
                    extras.push((rel / s.step_dur, ins));
                }
            }
        }
        let color_fn = |i: Instr, st: usize| judged.get(&(i, st)).copied();
        let ov = Overlay { playhead, note_color: &color_fn, extras: &extras, hands: self.cfg.show_hands };
        card(ui, |ui| {
            notation::staff(ui, &groove, w, 170.0, &ov);
            ui.add_space(10.0);
            let mut rows = groove.used_instruments();
            if rows.is_empty() {
                rows.push(Instr::HiHat);
            }
            notation::grid(ui, &groove, &rows, w, 40.0, false, &ov);
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                legend(ui, GREEN, "perfect");
                legend(ui, YELLOW, "good");
                legend(ui, RED, "missed / extra");
                ui.add_space(20.0);
                for ins in rows.iter() {
                    let lit = self.instr_flash.get(ins).map(|t| t.elapsed().as_secs_f32() < 0.15).unwrap_or(false);
                    let txt = RichText::new(ins.short()).size(15.0).color(if lit { Color32::BLACK } else { Color32::from_gray(220) });
                    let fill = if lit { ins.color() } else { Color32::from_gray(52) };
                    egui::Frame::new().fill(fill).corner_radius(10.0).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                        ui.label(txt);
                    });
                }
                let missing: Vec<&str> = rows.iter().filter(|i| self.cfg.note_for(**i).is_none()).map(|i| i.short()).collect();
                if !missing.is_empty() {
                    ui.label(RichText::new(format!("No pad set for: {} (see step 1)", missing.join(", "))).color(YELLOW));
                }
            });
        });
    }

    /// Run length buttons: 15 s, 30 s, 1 min, 2 min and endless. Shown in both modes.
    fn timer_buttons(&mut self, ui: &mut Ui) {
        let busy = matches!(self.run, Run::Running | Run::Armed);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Timer").strong());
            let opts: [(Option<f32>, &str); 5] = [
                (Some(15.0), "15 s"),
                (Some(30.0), "30 s"),
                (Some(60.0), "1 min"),
                (Some(120.0), "2 min"),
                (None, "\u{221E}  unendlich"),
            ];
            for (v, label) in opts {
                let sel = self.cfg.run_secs == v;
                let txt = RichText::new(label).size(16.0).strong().color(if sel { Color32::WHITE } else { Color32::from_gray(200) });
                let mut b = egui::Button::new(txt).min_size(vec2(84.0, 30.0)).selected(sel);
                if sel {
                    b = b.fill(Color32::from_rgb(170, 90, 30));
                }
                if ui.add_enabled(!busy || sel, b).clicked() && !busy {
                    self.cfg.run_secs = v;
                    self.dirty = true;
                }
            }
            let hint = match (self.cfg.run_secs, self.mode) {
                (Some(_), PlayMode::Song) => "counted from the start of the groove in the song",
                (Some(_), PlayMode::Dry) => "counted from the end of the count-in",
                (None, PlayMode::Song) => "until the music ends (or you press Stop)",
                (None, PlayMode::Dry) => "until you press Stop - stops by itself after two bars without a drum hit",
            };
            ui.label(RichText::new(hint).color(Color32::from_gray(160)));
        });
        ui.horizontal(|ui| {
            let r = ui.add_enabled(!busy, egui::Checkbox::new(&mut self.cfg.count_in, RichText::new("Count-in: one bar of clicks after your first hit").strong()));
            if r.changed() {
                self.dirty = true;
            }
            ui.label(RichText::new("(4 clicks in 4/4, 3 in 3/4, 6 in 6/8 - always audible, even with the click off)").color(Color32::from_gray(160)));
        });
    }

    /// Tempo (+/-) and beat shift for the song. Works before and during a run.
    fn song_tune_bar(&mut self, ui: &mut Ui) {
        let Some(file) = self.song_file.clone() else { return };
        let Some(mut setup) = self.cfg.song(&file).cloned() else { return };
        let (bpm0, off0, sig0, speed0) = (setup.bpm, setup.offset, setup.sig, setup.speed);
        let anchor = *self.shift_anchor.get_or_insert(setup.offset);
        let live = self.run == Run::Running;
        egui::Frame::new().fill(Color32::from_rgb(48, 52, 62)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Song tempo").strong());
                ui.label(RichText::new(format!("{:.2} BPM", setup.bpm)).size(22.0).strong().color(ACCENT));
                for (l, d) in [("-1", -1.0f32), ("-0.1", -0.1), ("-0.01", -0.01), ("+0.01", 0.01), ("+0.1", 0.1), ("+1", 1.0)] {
                    if ui.button(l).clicked() {
                        setup.bpm = ((setup.bpm + d) * 100.0).round() / 100.0;
                    }
                }
                if ui.add(egui::Button::new("Tempo & beat learn").selected(self.learn_open)).on_hover_text("Hit a pad on every beat to set tempo and shift").clicked() {
                    self.learn_open = !self.learn_open;
                }
                if let Some(d) = &self.detected {
                    if ui.button("Use detected").on_hover_text(format!("{:.2} BPM, first beat {:.3} s", d.bpm, d.first_beat)).clicked() {
                        setup.bpm = d.bpm;
                        setup.offset = d.first_beat;
                        self.shift_anchor = Some(d.first_beat);
                    }
                }
            });
            // practice speed: the song plays slower (same pitch) and the bars follow it
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Slow down").strong());
                let song_bpm = setup.bpm.max(1.0);
                let mut pb = setup.play_bpm();
                let col = if (setup.speed - 1.0).abs() < 1e-3 { Color32::from_gray(200) } else { Color32::from_rgb(120, 200, 255) };
                ui.label(RichText::new(format!("{pb:.1} BPM")).size(22.0).strong().color(col));
                for (l, d) in [("-5", -5.0f32), ("-1", -1.0)] {
                    if ui.button(l).clicked() {
                        pb += d;
                    }
                }
                ui.add(egui::Slider::new(&mut pb, (song_bpm * 0.4)..=(song_bpm * 1.2)).show_value(false));
                for (l, d) in [("+1", 1.0f32), ("+5", 5.0)] {
                    if ui.button(l).clicked() {
                        pb += d;
                    }
                }
                let pct = (setup.speed * 100.0).round();
                ui.label(RichText::new(format!("{pct:.0} % of the song tempo")).color(Color32::from_gray(170)));
                if ui.add_enabled((setup.speed - 1.0).abs() > 1e-3, egui::Button::new("Normal speed")).clicked() {
                    pb = song_bpm;
                }
                let mut sp = (pb.clamp(song_bpm * 0.4, song_bpm * 1.2) / song_bpm * 1000.0).round() / 1000.0;
                if (sp - 1.0).abs() < 0.002 {
                    sp = 1.0;
                }
                setup.speed = sp;
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Time").strong());
                let mut sig = setup.sig;
                if sig_combo(ui, "playsongsig", &mut sig) {
                    setup.sig = sig;
                }
                let g = self.play_groove();
                if g.sig != setup.sig {
                    ui.label(RichText::new(format!("The song is {} but the groove is {} - they should be the same.", setup.sig.label(), g.sig.label())).color(YELLOW));
                    if ui.button(format!("Set the song to {}", g.sig.label())).clicked() {
                        setup.sig = g.sig;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Beat shift").strong());
                let mut shift_ms = (setup.offset - anchor) * 1000.0;
                let resp = ui.add(
                    egui::Slider::new(&mut shift_ms, -400.0..=400.0)
                        .step_by(1.0)
                        .suffix(" ms")
                        .clamping(egui::SliderClamping::Never),
                );
                if resp.changed() {
                    setup.offset = (anchor + shift_ms / 1000.0).max(0.0);
                }
                let beat = 60.0 / setup.bpm;
                for (l, d) in [("-1 beat", -beat), ("-10 ms", -0.01), ("+10 ms", 0.01), ("+1 beat", beat)] {
                    if ui.button(l).clicked() {
                        setup.offset = (setup.offset + d).max(0.0);
                    }
                }
                ui.label(RichText::new(format!("bar 1 at {:.3} s", setup.offset)).color(Color32::from_gray(170)));
            });
            ui.label(
                RichText::new("Slow down plays the song slower with the same pitch; the bars, the click and the notes follow it. The song tempo itself is not changed.")
                    .small()
                    .color(Color32::from_gray(160)),
            );
            let hint = if live {
                "Changes apply right away. If the click is ahead of the song, slide right; if it is behind, slide left. Keys: Up/Down = tempo 0.01, Left/Right = shift 5 ms"
            } else {
                "Line the click up with the song: slide right if the click comes too early, left if too late. Keys: Up/Down = tempo 0.01, Left/Right = shift 5 ms"
            };
            ui.label(RichText::new(hint).small().color(Color32::from_gray(160)));
        });
        if !ui.ctx().wants_keyboard_input() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowUp) {
                    setup.bpm += 0.01;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    setup.bpm -= 0.01;
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    setup.offset += 0.005;
                }
                if i.key_pressed(egui::Key::ArrowLeft) {
                    setup.offset = (setup.offset - 0.005).max(0.0);
                }
            });
        }
        setup.bpm = ((setup.bpm * 100.0).round() / 100.0).clamp(40.0, 240.0);
        if setup.sig != sig0 {
            if let Some(x) = self.cfg.song_mut(&file) {
                x.sig = setup.sig;
            }
            self.dirty = true;
        }
        if setup.speed != speed0 {
            if let Some(x) = self.cfg.song_mut(&file) {
                x.speed = setup.speed;
            }
            self.dirty = true;
        }
        if setup.bpm != bpm0 || setup.offset != off0 {
            let (b, o) = (setup.bpm as f64, setup.offset as f64);
            if let Some(x) = self.cfg.song_mut(&file) {
                *x = setup;
            }
            self.dirty = true;
            if live {
                let t = self.engine.time();
                if let Some(s) = self.session.as_mut() {
                    s.realign(t, o, b);
                }
            }
        }
    }

    /// "Play groove": hear the groove with synthesized drums, four times, at a chosen tempo.
    fn listen_row(&mut self, ui: &mut Ui, g: &Groove) {
        if self.listen_bpm <= 0.0 {
            self.listen_bpm = self.cfg.dry_bpm;
        }
        // stop when another groove is shown
        if self.groove_play.as_ref().map(|p| p.id != g.id).unwrap_or(false) {
            self.stop_groove_sound();
        }
        let playing = self.groove_play.is_some() && self.groove_play_pos().is_some();
        ui.horizontal_wrapped(|ui| {
            let label = if playing { "\u{25A0}  Stop" } else { "\u{25B6}  Play groove (4x)" };
            let b = egui::Button::new(RichText::new(label).size(16.0).strong().color(Color32::WHITE))
                .min_size(vec2(170.0, 30.0))
                .fill(if playing { Color32::from_rgb(150, 60, 50) } else { Color32::from_rgb(170, 90, 30) });
            if ui.add(b).on_hover_text("Hear the groove with drum sounds: crash, hi-hat, snare, toms and bass drum").clicked() {
                if playing {
                    self.stop_groove_sound();
                } else {
                    self.play_groove_sound(g, self.listen_bpm as f64);
                }
            }
            if let Some((p, lp)) = self.groove_play_pos().filter(|_| playing) {
                let bar = (p / (g.steps_per_bar as f64)).floor() as usize + 1;
                ui.label(RichText::new(format!("pass {} of 4, bar {bar}", lp + 1)).color(Color32::from_gray(190)));
            }
            ui.add_space(12.0);
            ui.label("Tempo");
            let before = self.listen_bpm;
            for (l, d) in [("-5", -5.0f32), ("-1", -1.0)] {
                if ui.button(l).clicked() {
                    self.listen_bpm += d;
                }
            }
            ui.add(egui::DragValue::new(&mut self.listen_bpm).speed(0.3).range(30.0..=240.0).fixed_decimals(0).suffix(" BPM"));
            for (l, d) in [("+1", 1.0f32), ("+5", 5.0)] {
                if ui.button(l).clicked() {
                    self.listen_bpm += d;
                }
            }
            // a song this groove belongs to: offer its tempo
            let song_bpm = self.songs_for_groove(&g.id).first().and_then(|(f, _)| self.cfg.song(f)).map(|s| s.play_bpm());
            if let Some(sb) = song_bpm {
                if ui.button(format!("Song tempo ({sb:.0})")).clicked() {
                    self.listen_bpm = sb.round();
                }
            }
            if ui.button(format!("Dry tempo ({:.0})", self.cfg.dry_bpm)).clicked() {
                self.listen_bpm = self.cfg.dry_bpm;
            }
            self.listen_bpm = self.listen_bpm.clamp(30.0, 240.0).round();
            // a new tempo while playing: start again at the new tempo
            if playing && self.listen_bpm != before {
                self.play_groove_sound(g, self.listen_bpm as f64);
            }
        });
        ui.add_space(6.0);
    }

    /// Tempo control for dry practice. Works before and during a run.
    fn dry_bpm_control(&mut self, ui: &mut Ui) {
        let mut bpm = self.cfg.dry_bpm;
        let before = bpm;
        egui::Frame::new().fill(Color32::from_rgb(48, 52, 62)).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Dry tempo").strong());
                ui.label(RichText::new(format!("{bpm:.0} BPM")).size(22.0).strong().color(ACCENT));
                for (l, d) in [("-5", -5.0), ("-1", -1.0)] {
                    if ui.button(l).clicked() {
                        bpm += d;
                    }
                }
                ui.add(egui::Slider::new(&mut bpm, 40.0..=240.0).show_value(false).step_by(1.0));
                for (l, d) in [("+1", 1.0), ("+5", 5.0)] {
                    if ui.button(l).clicked() {
                        bpm += d;
                    }
                }
                ui.add(egui::DragValue::new(&mut bpm).speed(0.2).range(40.0..=240.0).fixed_decimals(0).suffix(" BPM"));
                if ui.button("Tap").clicked() {
                    self.add_tap(secs_since_start(Instant::now()));
                    if let Some(b) = self.tap_bpm() {
                        bpm = b.round() as f32;
                    }
                }
                let live = self.run == Run::Running;
                let hint = if live {
                    "Changes apply right away. Arrow keys Up/Down: +1/-1"
                } else {
                    "Arrow keys Up/Down: +1/-1. Tap 4+ times to set by feel"
                };
                ui.label(RichText::new(hint).small().color(Color32::from_gray(160)));
            });
        });
        if !ui.ctx().wants_keyboard_input() {
            ui.input(|i| {
                if i.key_pressed(egui::Key::ArrowUp) {
                    bpm += 1.0;
                }
                if i.key_pressed(egui::Key::ArrowDown) {
                    bpm -= 1.0;
                }
            });
        }
        let bpm = bpm.round().clamp(40.0, 240.0);
        if bpm != before {
            self.cfg.dry_bpm = bpm;
            self.dirty = true;
            if self.run == Run::Running {
                let t = self.engine.time();
                if let Some(s) = self.session.as_mut() {
                    s.retempo(t, bpm as f64);
                }
            }
        }
    }

    fn ui_results(&mut self, ui: &mut Ui) {
        let mut open_history = false;
        self.ui_results_card(ui, &mut open_history);
        if open_history {
            let today = chrono::Local::now().date_naive();
            self.hist_month = super::history_view::first_of_month(today);
            self.hist_sel = HistSel::Day(today);
            self.tab = Tab::History;
        }
    }

    fn ui_results_card(&mut self, ui: &mut Ui, open_history: &mut bool) {
        let Some(s) = &self.session else { return };
        card(ui, |ui| {
            let acc = s.accuracy() * 100.0;
            let grade = if acc >= 95.0 {
                "Excellent!"
            } else if acc >= 85.0 {
                "Great"
            } else if acc >= 70.0 {
                "Good"
            } else if acc >= 50.0 {
                "Getting there"
            } else {
                "Keep practising"
            };
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Your score").color(Color32::from_gray(170)));
                    ui.label(RichText::new(format!("{}", s.points)).size(44.0).strong().color(ACCENT));
                    ui.label(RichText::new(grade).size(18.0).strong());
                    if let Some(r) = &s.stop_reason {
                        ui.label(RichText::new(r).color(Color32::from_gray(170)));
                    }
                });
                ui.add_space(30.0);
                if ui.button(RichText::new("Open history").size(15.0)).on_hover_text("Saved. See today's runs in the calendar").clicked() {
                    *open_history = true;
                }
                ui.add_space(30.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Accuracy {acc:.0}%")).size(20.0).strong());
                    ui.label(format!("{} perfect, {} good, {} missed, {} extra hits", s.perfect, s.good, s.miss, s.extra));
                    ui.label(format!("Best streak {}   Level {}   {:.1} BPM", s.best_streak, s.difficulty.name(), s.bpm));
                    if !s.offsets.is_empty() {
                        let avg = s.offsets.iter().sum::<f64>() / s.offsets.len() as f64 * 1000.0;
                        let tend = if avg.abs() < 8.0 {
                            "Your timing is centred on the beat.".to_string()
                        } else if avg < 0.0 {
                            format!("You tend to play {:.0} ms early (rushing).", -avg)
                        } else {
                            format!("You tend to play {:.0} ms late (dragging).", avg)
                        };
                        ui.label(tend);
                    }
                });
                ui.add_space(30.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new("Per instrument").strong());
                    for ins in s.groove.used_instruments() {
                        let tot = s.expected.iter().filter(|e| e.instr == ins && e.judge.is_some()).count();
                        let ok = s
                            .expected
                            .iter()
                            .filter(|e| e.instr == ins && matches!(e.judge, Some(Judge::Perfect) | Some(Judge::Good)))
                            .count();
                        let pct = if tot > 0 { ok as f64 / tot as f64 * 100.0 } else { 0.0 };
                        ui.label(format!("{}: {ok} of {tot} hit ({pct:.0}%)", ins.short()));
                    }
                });
            });
        });
    }
}
