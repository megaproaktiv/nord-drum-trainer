//! The app icon, drawn in code in the look of the drum module from the handbook:
//! a red panel with a red LED display and six round black pads (no logo, no lettering).

pub const SIZE: u32 = 512;

type Rgba = [f32; 4];

fn rounded_rect(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = (x0 + x1) / 2.0;
    let cy = (y0 + y1) / 2.0;
    let hx = (x1 - x0) / 2.0 - r;
    let hy = (y1 - y0) / 2.0 - r;
    let dx = (px - cx).abs() - hx;
    let dy = (py - cy).abs() - hy;
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r
}

fn capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (vx, vy) = (bx - ax, by - ay);
    let (wx, wy) = (px - ax, py - ay);
    let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    let (dx, dy) = (wx - vx * t, wy - vy * t);
    (dx * dx + dy * dy).sqrt()
}

fn over(dst: &mut Rgba, c: [f32; 3], a: f32) {
    let a = a.clamp(0.0, 1.0);
    for i in 0..3 {
        dst[i] = c[i] * a + dst[i] * (1.0 - a);
    }
    dst[3] = a + dst[3] * (1.0 - a);
}

/// Segment lines of one seven-segment digit in a cell (x, y, w, h): a b c d e f g.
fn segments(x: f32, y: f32, w: f32, h: f32) -> [(f32, f32, f32, f32); 7] {
    let g = w * 0.12;
    let (l, r, t, m, b) = (x, x + w, y, y + h / 2.0, y + h);
    [
        (l + g, t, r - g, t),
        (r, t + g, r, m - g),
        (r, m + g, r, b - g),
        (l + g, b, r - g, b),
        (l, m + g, l, b - g),
        (l, t + g, l, m - g),
        (l + g, m, r - g, m),
    ]
}

fn sample(px: f32, py: f32) -> Rgba {
    let mut c: Rgba = [0.0; 4];
    let (x0, y0, x1, y1, rad) = (0.09, 0.09, 0.91, 0.91, 0.18);

    // soft shadow under the tile
    let ds = rounded_rect(px, py - 0.018, x0, y0, x1, y1, rad);
    if ds > -0.02 {
        over(&mut c, [0.0, 0.0, 0.0], 0.38 * (1.0 - (ds + 0.02) / 0.05).clamp(0.0, 1.0));
    }

    // the red panel
    let d = rounded_rect(px, py, x0, y0, x1, y1, rad);
    if d > 0.0 {
        return c;
    }
    let shade = 1.0 - (py - y0) / (y1 - y0);
    let red = [0.62 + 0.24 * shade, 0.07 + 0.05 * shade, 0.09 + 0.05 * shade];
    over(&mut c, red, 1.0);
    // darker rim and a light top edge
    if d > -0.012 {
        over(&mut c, [0.35, 0.02, 0.04], 0.6);
    } else if d > -0.02 && py < 0.5 {
        over(&mut c, [1.0, 0.55, 0.55], 0.25 * shade);
    }

    // LED display window
    let (dx0, dy0, dx1, dy1) = (0.27, 0.16, 0.73, 0.38);
    let dd = rounded_rect(px, py, dx0, dy0, dx1, dy1, 0.035);
    if dd < 0.0 {
        over(&mut c, [0.07, 0.02, 0.02], 1.0);
        if dd > -0.008 {
            over(&mut c, [0.0, 0.0, 0.0], 0.8);
        }
        // two digits "8 8": every segment lit, with a glow
        let mut best = f32::MAX;
        for k in 0..2 {
            let x = 0.335 + k as f32 * 0.195;
            for (ax, ay, bx, by) in segments(x, 0.205, 0.135, 0.13) {
                best = best.min(capsule(px, py, ax, ay, bx, by));
            }
        }
        let t = 0.0145;
        if best < t {
            over(&mut c, [1.0, 0.16, 0.12], 1.0);
            if best < t * 0.45 {
                over(&mut c, [1.0, 0.55, 0.45], 0.6);
            }
        } else {
            over(&mut c, [1.0, 0.1, 0.08], 0.35 * (1.0 - (best - t) / 0.03).clamp(0.0, 1.0));
        }
    }

    // a small status LED next to the display
    let ld = ((px - 0.81).powi(2) + (py - 0.27).powi(2)).sqrt();
    if ld < 0.07 {
        over(&mut c, [1.0, 0.75, 0.6], 0.5 * (1.0 - ld / 0.07).powi(2));
    }
    if ld < 0.026 {
        over(&mut c, [0.25, 0.0, 0.0], 1.0);
        if ld < 0.02 {
            over(&mut c, [1.0, 0.85, 0.75], 1.0);
        }
    }

    // six pads: two rows of three
    for (row, cy) in [0.585f32, 0.775].iter().enumerate() {
        for (col, cx) in [0.29f32, 0.5, 0.71].iter().enumerate() {
            let r = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
            let pr = 0.083;
            if r < pr + 0.026 {
                // shadow of the pad on the panel
                over(&mut c, [0.15, 0.0, 0.02], 0.5 * (1.0 - (r - pr) / 0.026).clamp(0.0, 1.0));
            }
            let hit = row == 0 && col == 1;
            if r < pr + 0.012 {
                let ring = if hit { [1.0, 0.6, 0.15] } else { [0.78, 0.78, 0.8] };
                over(&mut c, ring, 1.0);
            }
            if r < pr {
                let hx = px - (cx - pr * 0.35);
                let hy = py - (cy - pr * 0.4);
                let h = (1.0 - (hx * hx + hy * hy).sqrt() / (pr * 1.25)).clamp(0.0, 1.0);
                let v = 0.09 + 0.2 * h * h;
                over(&mut c, [v, v, v * 1.05], 1.0);
            }
            if hit && r < pr + 0.05 && r >= pr + 0.012 {
                over(&mut c, [1.0, 0.65, 0.2], 0.45 * (1.0 - (r - pr - 0.012) / 0.038));
            }
        }
    }
    c
}

/// RGBA pixels (straight alpha), `n` x `n`.
pub fn pixels(n: u32) -> Vec<u8> {
    let n = n as usize;
    let ss = 3usize;
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut acc = [0.0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let px = (x as f32 + (sx as f32 + 0.5) / ss as f32) / n as f32;
                    let py = (y as f32 + (sy as f32 + 0.5) / ss as f32) / n as f32;
                    let s = sample(px, py);
                    // s is premultiplied by construction of `over` on a transparent start
                    for i in 0..4 {
                        acc[i] += s[i];
                    }
                }
            }
            let k = (ss * ss) as f32;
            let a = acc[3] / k;
            let o = (y * n + x) * 4;
            for i in 0..3 {
                let v = if a > 0.0 { acc[i] / k / a } else { 0.0 };
                out[o + i] = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            out[o + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    out
}

pub fn icon_data() -> egui::IconData {
    egui::IconData { rgba: pixels(SIZE), width: SIZE, height: SIZE }
}

pub fn save_png(path: &std::path::Path, size: u32) -> Result<(), String> {
    let size = size.clamp(16, 2048);
    image::save_buffer(path, &pixels(size), size, size, image::ColorType::Rgba8).map_err(|e| e.to_string())
}
