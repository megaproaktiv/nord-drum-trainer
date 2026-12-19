use crate::model::{Groove, Instr};
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

pub const INK: Color32 = Color32::from_rgb(30, 32, 38);
pub const PAPER: Color32 = Color32::from_rgb(246, 244, 238);

pub struct Overlay<'a> {
    /// playhead position in groove steps (0..total_steps)
    pub playhead: Option<f64>,
    /// colour for a note that has been judged
    pub note_color: &'a dyn Fn(Instr, usize) -> Option<Color32>,
    /// wrong / extra hits: (position in steps, instrument)
    pub extras: &'a [(f64, Instr)],
    /// show right / left hand under the notes
    pub hands: bool,
}

/// What was clicked in an editable grid.
pub enum GridClick {
    Note(Instr, usize),
    Hand(usize),
}


fn step_x(left: f32, bar_w: f32, spb: usize, step_f: f64) -> f32 {
    let bar = (step_f / spb as f64).floor();
    let within = step_f - bar * spb as f64;
    let pad = bar_w * 0.06;
    let inner = bar_w - pad * 2.0;
    left + bar as f32 * bar_w + pad + (within as f32 + 0.5) * inner / spb as f32
}

/// Draw the groove as drum notation on a five-line staff.
pub fn staff(ui: &mut Ui, g: &Groove, width: f32, height: f32, ov: &Overlay) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 6.0, PAPER);
    let sp = (height / 9.0).min(16.0); // line spacing
    let bottom = rect.center().y + sp * 2.0 + sp * 0.8;
    let y = |pos: i32| bottom - pos as f32 * sp / 2.0;
    let left = rect.left() + 58.0;
    let right = rect.right() - 14.0;
    let ink = Stroke::new(1.2_f32, INK);
    for l in 0..5 {
        let yy = y(l * 2);
        p.line_segment([pos2(rect.left() + 12.0, yy), pos2(right, yy)], Stroke::new(1.0_f32, INK));
    }
    // percussion clef + 4/4
    let cx = rect.left() + 22.0;
    p.rect_filled(Rect::from_min_max(pos2(cx, y(6)), pos2(cx + 3.5, y(2))), 0.0, INK);
    p.rect_filled(Rect::from_min_max(pos2(cx + 7.0, y(6)), pos2(cx + 10.5, y(2))), 0.0, INK);
    let tf = FontId::proportional(sp * 2.1);
    p.text(pos2(cx + 24.0, y(6)), Align2::CENTER_CENTER, format!("{}", g.sig.num), tf.clone(), INK);
    p.text(pos2(cx + 24.0, y(2)), Align2::CENTER_CENTER, format!("{}", g.sig.den), tf, INK);

    let spb = g.steps_per_bar;
    let bar_w = (right - left) / g.bars as f32;
    // bar lines
    for b in 1..=g.bars {
        let x = left + b as f32 * bar_w;
        let w = if b == g.bars { 2.5 } else { 1.0_f32 };
        p.line_segment([pos2(x, y(0)), pos2(x, y(8))], Stroke::new(w, INK));
    }
    // beat shading
    let per_beat = g.steps_per_beat();
    let r = sp * 0.5;
    let beam_y = y(14);
    let group = if g.sig.den == 8 && g.sig.num % 3 == 0 {
        per_beat * 3
    } else if g.grid_note() >= 16 || g.sig.den >= 8 {
        per_beat.max(2)
    } else {
        per_beat * 2
    };
    let mut stems: Vec<(usize, f32)> = Vec::new();
    for step in 0..g.total_steps() {
        let x = step_x(left, bar_w, spb, step as f64);
        let notes: Vec<Instr> = Instr::ALL.iter().copied().filter(|i| g.has(*i, step)).collect();
        if notes.is_empty() {
            continue;
        }
        let mut lowest = i32::MAX;
        for i in &notes {
            let pos = i.staff_pos();
            lowest = lowest.min(pos);
            let col = (ov.note_color)(*i, step).unwrap_or(INK);
            let c = pos2(x, y(pos));
            if pos >= 10 {
                p.line_segment([pos2(x - r * 1.8, y(10)), pos2(x + r * 1.8, y(10))], ink);
            }
            if i.is_cymbal() {
                let st = Stroke::new(2.0_f32, col);
                p.line_segment([c + vec2(-r, -r), c + vec2(r, r)], st);
                p.line_segment([c + vec2(-r, r), c + vec2(r, -r)], st);
            } else {
                p.circle_filled(c, r * 1.05, col);
            }
        }
        let sx = x + r;
        p.line_segment([pos2(sx, y(lowest) - r * 0.3), pos2(sx, beam_y)], ink);
        stems.push((step, sx));
    }
    // beams
    let beams = if g.grid_note() >= 16 { 2 } else { 1 };
    let mut i = 0;
    while i < stems.len() {
        let gi = stems[i].0 / group;
        let mut j = i;
        while j + 1 < stems.len() && stems[j + 1].0 / group == gi {
            j += 1;
        }
        for k in 0..beams {
            let yy = beam_y + k as f32 * sp * 0.6;
            if j > i {
                p.rect_filled(
                    Rect::from_min_max(pos2(stems[i].1, yy), pos2(stems[j].1 + 1.2, yy + sp * 0.35)),
                    0.0,
                    INK,
                );
            } else {
                let sx = stems[i].1;
                p.line_segment([pos2(sx, yy), pos2(sx + sp * 0.9, yy + sp * 1.0)], Stroke::new(2.0_f32, INK));
            }
        }
        i = j + 1;
    }
    if ov.hands {
        for &(st, h) in &g.sticking {
            if st < g.total_steps() {
                let x = step_x(left, bar_w, spb, st as f64);
                p.text(pos2(x, y(0) + sp * 1.25), Align2::CENTER_CENTER, h.to_string(), FontId::proportional(sp * 1.05), INK);
            }
        }
    }
    for &(pos, ins) in ov.extras {
        let x = step_x(left, bar_w, spb, pos);
        let c = pos2(x, y(ins.staff_pos()));
        p.circle_stroke(c, r * 1.3, Stroke::new(2.0_f32, Color32::from_rgb(220, 70, 60)));
    }
    if let Some(ph) = ov.playhead {
        let x = step_x(left, bar_w, spb, ph - 0.5);
        p.line_segment(
            [pos2(x, rect.top() + 6.0), pos2(x, rect.bottom() - 6.0)],
            Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(230, 120, 40, 200)),
        );
    }
}

/// Draw the groove as a counting grid like the practice sheets. If `editable`, cells toggle on
/// click and the toggled (instrument, step) is returned.
pub fn grid(
    ui: &mut Ui,
    g: &Groove,
    rows: &[Instr],
    width: f32,
    row_h: f32,
    editable: bool,
    ov: &Overlay,
) -> Option<GridClick> {
    let head_w = 110.0;
    let hand_row = ov.hands && (editable || !g.sticking.is_empty());
    let n_rows = rows.len() + hand_row as usize;
    let total = g.total_steps();
    let cell_w = ((width - head_w) / total as f32).max(16.0);
    let w = head_w + cell_w * total as f32;
    let h = row_h * (n_rows as f32 + 1.0);
    let sense = if editable { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), sense);
    let p = ui.painter_at(rect);
    let line = Stroke::new(1.0_f32, Color32::from_gray(185));
    p.rect_filled(rect, 4.0, Color32::WHITE);
    let cur = ov.playhead.map(|x| (x.floor() as usize).min(total.saturating_sub(1)));
    let cell = |r: usize, c: usize| -> Rect {
        Rect::from_min_size(
            pos2(rect.left() + head_w + c as f32 * cell_w, rect.top() + r as f32 * row_h),
            vec2(cell_w, row_h),
        )
    };
    // header
    for (ri, _) in rows.iter().enumerate() {
        let rr = Rect::from_min_size(pos2(rect.left(), rect.top() + (ri + 1) as f32 * row_h), vec2(head_w, row_h));
        let shade = if ri % 2 == 0 { Color32::from_gray(236) } else { Color32::WHITE };
        p.rect_filled(Rect::from_min_max(rr.min, pos2(rect.right(), rr.max.y)), 0.0, shade);
    }
    p.rect_filled(
        Rect::from_min_size(rect.min, vec2(head_w, h)),
        0.0,
        Color32::from_gray(222),
    );
    if let Some(c) = cur {
        let r0 = cell(0, c);
        p.rect_filled(
            Rect::from_min_max(r0.min, pos2(r0.max.x, rect.bottom())),
            0.0,
            Color32::from_rgba_unmultiplied(255, 170, 60, 90),
        );
    }
    for c in 0..total {
        let r0 = cell(0, c);
        let label = g.count_label(c);
        let strong = c % g.steps_per_beat() == 0;
        p.text(
            r0.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(if strong { 15.0 } else { 13.0 }),
            if strong { INK } else { Color32::from_gray(90) },
        );
    }
    for (ri, ins) in rows.iter().enumerate() {
        let rr = Rect::from_min_size(pos2(rect.left(), rect.top() + (ri + 1) as f32 * row_h), vec2(head_w, row_h));
        p.text(
            rr.left_center() + vec2(10.0, 0.0),
            Align2::LEFT_CENTER,
            ins.short(),
            FontId::proportional(14.0),
            INK,
        );
        p.circle_filled(rr.right_center() - vec2(10.0, 0.0), 4.0, ins.color());
        for c in 0..total {
            if g.has(*ins, c) {
                let cr = cell(ri + 1, c);
                let col = (ov.note_color)(*ins, c).unwrap_or(INK);
                let rad = (row_h.min(cell_w) * 0.18).max(3.0);
                if ins.is_cymbal() {
                    let st = Stroke::new(2.0_f32, col);
                    let ctr = cr.center();
                    p.line_segment([ctr + vec2(-rad, -rad), ctr + vec2(rad, rad)], st);
                    p.line_segment([ctr + vec2(-rad, rad), ctr + vec2(rad, -rad)], st);
                } else {
                    p.circle_filled(cr.center(), rad, col);
                }
                if (ov.note_color)(*ins, c).is_some() {
                    p.rect_stroke(cr.shrink(3.0), 3.0, Stroke::new(2.0_f32, col), StrokeKind::Inside);
                }
            }
        }
    }
    for &(pos, ins) in ov.extras {
        if let Some(ri) = rows.iter().position(|r| *r == ins) {
            let c = (pos.round() as usize).min(total - 1);
            let cr = cell(ri + 1, c);
            let x = rect.left() + head_w + pos as f32 * cell_w + cell_w * 0.5;
            p.circle_stroke(pos2(x.clamp(cr.left() - cell_w, cr.right() + cell_w), cr.center().y), 6.0, Stroke::new(2.0_f32, Color32::from_rgb(220, 70, 60)));
        }
    }
    if hand_row {
        let ri = rows.len() + 1;
        let rr = Rect::from_min_size(pos2(rect.left(), rect.top() + ri as f32 * row_h), vec2(head_w, row_h));
        p.rect_filled(Rect::from_min_max(rr.min, pos2(rect.right(), rr.max.y)), 0.0, Color32::from_rgb(232, 238, 246));
        p.rect_filled(rr, 0.0, Color32::from_gray(222));
        p.text(rr.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, "Hand (R / L)", FontId::proportional(13.0), INK);
        for c in 0..total {
            if let Some(hc) = g.hand(c) {
                p.text(cell(ri, c).center(), Align2::CENTER_CENTER, hc.to_string(), FontId::proportional(15.0), Color32::from_rgb(30, 60, 140));
            }
        }
    }
    // grid lines
    for r in 0..=n_rows + 1 {
        let yy = rect.top() + r as f32 * row_h;
        p.line_segment([pos2(rect.left(), yy), pos2(rect.right(), yy)], line);
    }
    p.line_segment([pos2(rect.left() + head_w, rect.top()), pos2(rect.left() + head_w, rect.bottom())], line);
    for c in 1..=total {
        let x = rect.left() + head_w + c as f32 * cell_w;
        let bar_end = c % g.steps_per_bar == 0;
        p.line_segment(
            [pos2(x, rect.top()), pos2(x, rect.bottom())],
            if bar_end { Stroke::new(2.0_f32, Color32::from_gray(90)) } else { line },
        );
    }
    p.rect_stroke(rect, 4.0, line, StrokeKind::Inside);

    if editable {
        if let Some(pos) = resp.interact_pointer_pos() {
            if resp.clicked() {
                return hit_index(pos, rect, head_w, cell_w, row_h, n_rows, total).map(|(r, c)| {
                    if r < rows.len() {
                        GridClick::Note(rows[r], c)
                    } else {
                        GridClick::Hand(c)
                    }
                });
            }
        }
        if resp.hovered() {
            if let Some(pos) = ui.ctx().pointer_hover_pos() {
                if let Some((ri, c)) = hit_index(pos, rect, head_w, cell_w, row_h, n_rows, total) {
                    p.rect_stroke(cell(ri + 1, c).shrink(1.0), 2.0, Stroke::new(2.0_f32, Color32::from_rgb(60, 140, 230)), StrokeKind::Inside);
                }
            }
        }
    }
    None
}

fn hit_index(pos: Pos2, rect: Rect, head_w: f32, cell_w: f32, row_h: f32, n_rows: usize, total: usize) -> Option<(usize, usize)> {
    let x = pos.x - rect.left() - head_w;
    let yv = pos.y - rect.top() - row_h;
    if x < 0.0 || yv < 0.0 {
        return None;
    }
    let c = (x / cell_w) as usize;
    let r = (yv / row_h) as usize;
    if c < total && r < n_rows {
        Some((r, c))
    } else {
        None
    }
}

