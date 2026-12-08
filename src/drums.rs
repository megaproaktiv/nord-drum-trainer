//! A small drum synthesizer: renders a groove (crash, hi-hat, snare, three toms, bass drum)
//! into a stereo clip so it can be heard before practising it.

use crate::model::{Groove, Instr};
use std::f32::consts::TAU;

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        // xorshift32 -> -1..1
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// One-pole high-pass filter.
struct HighPass {
    a: f32,
    x1: f32,
    y1: f32,
}

impl HighPass {
    fn new(fc: f32, sr: f32) -> HighPass {
        let rc = 1.0 / (TAU * fc);
        let dt = 1.0 / sr;
        HighPass { a: rc / (rc + dt), x1: 0.0, y1: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.a * (self.y1 + x - self.x1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// Seconds that one instrument rings.
fn length(ins: Instr) -> f32 {
    match ins {
        Instr::Bass => 0.45,
        Instr::Snare => 0.3,
        Instr::HiHat => 0.12,
        Instr::Crash => 1.8,
        Instr::Tom1 | Instr::Tom2 | Instr::Tom3 => 0.55,
    }
}

/// (left, right) gain: a little stereo spread like a drum kit seen from the drummer.
fn pan(ins: Instr) -> (f32, f32) {
    match ins {
        Instr::HiHat => (1.0, 0.7),
        Instr::Crash => (1.0, 0.75),
        Instr::Tom1 => (1.0, 0.8),
        Instr::Tom2 => (0.85, 0.95),
        Instr::Tom3 => (0.7, 1.0),
        _ => (1.0, 1.0),
    }
}

/// Mono sound of one hit, `sr` samples per second.
pub fn voice(ins: Instr, sr: u32, seed: u32) -> Vec<f32> {
    let srf = sr as f32;
    let n = (length(ins) * srf) as usize;
    let mut rng = Rng(seed.max(1).wrapping_mul(2654435761).max(1));
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut phase2 = 0.0f32;
    // metal: six square waves at inharmonic ratios, like a classic drum machine cymbal
    let metal_f = [205.3f32, 304.4, 369.6, 522.7, 540.0, 800.0];
    let mut metal_ph = [0.0f32; 6];
    let mut hp1 = HighPass::new(6500.0, srf);
    let mut hp2 = HighPass::new(6500.0, srf);
    let mut hp_snare = HighPass::new(1200.0, srf);
    for i in 0..n {
        let t = i as f32 / srf;
        let v = match ins {
            Instr::Bass => {
                let f = 48.0 + 115.0 * (-t / 0.035).exp();
                phase += TAU * f / srf;
                phase.sin() * (-t / 0.2).exp() * 0.95 + rng.next() * (-t / 0.003).exp() * 0.25
            }
            Instr::Snare => {
                phase += TAU * 185.0 / srf;
                phase2 += TAU * 330.0 / srf;
                let tone = phase.sin() * (-t / 0.055).exp() * 0.45 + phase2.sin() * (-t / 0.035).exp() * 0.2;
                let noise = hp_snare.run(rng.next()) * (-t / 0.1).exp() * 0.7;
                tone + noise
            }
            Instr::HiHat | Instr::Crash => {
                let mut m = 0.0;
                for (k, f) in metal_f.iter().enumerate() {
                    metal_ph[k] = (metal_ph[k] + f * 1.7 / srf).fract();
                    m += if metal_ph[k] < 0.5 { 1.0 } else { -1.0 };
                }
                let raw = m / 6.0 * 0.6 + rng.next() * 0.5;
                let s = hp2.run(hp1.run(raw));
                if ins == Instr::HiHat {
                    s * (-t / 0.028).exp() * 1.1
                } else {
                    let attack = (t / 0.004).min(1.0);
                    s * attack * ((-t / 0.55).exp() * 0.8 + (-t / 0.06).exp() * 0.5)
                }
            }
            Instr::Tom1 | Instr::Tom2 | Instr::Tom3 => {
                let base = match ins {
                    Instr::Tom1 => 200.0,
                    Instr::Tom2 => 150.0,
                    _ => 105.0,
                };
                let f = base * (1.0 + 0.45 * (-t / 0.05).exp());
                phase += TAU * f / srf;
                phase.sin() * (-t / 0.22).exp() * 0.75 + rng.next() * (-t / 0.006).exp() * 0.15
            }
        };
        out.push(v);
    }
    out
}

/// Seconds per grid step of `g` at `bpm` (the beat is the bottom note of the time signature).
pub fn step_secs(g: &Groove, bpm: f64) -> f64 {
    60.0 / bpm.max(1.0) / g.steps_per_beat() as f64
}

/// The groove played `loops` times at `bpm`, as interleaved stereo at `sr`.
pub fn render(g: &Groove, bpm: f64, loops: usize, sr: u32) -> Vec<f32> {
    let step = step_secs(g, bpm);
    let total = g.steps_per_bar * g.bars;
    let secs = loops as f64 * total as f64 * step + 2.0;
    let frames = (secs * sr as f64) as usize;
    let mut buf = vec![0.0f32; frames * 2];
    // one sound per instrument, with a few variations so repeated hits don't sound identical
    let mut cache: Vec<(Instr, Vec<Vec<f32>>)> = Vec::new();
    for ins in Instr::ALL {
        let v: Vec<Vec<f32>> = (0..3).map(|k| voice(ins, sr, 17 + k * 101 + ins as u32 * 7)).collect();
        cache.push((ins, v));
    }
    let mut n = 0usize;
    for lp in 0..loops {
        for &(ins, s) in &g.hits {
            let t = (lp * total + s) as f64 * step;
            let start = (t * sr as f64).round() as usize;
            let Some((_, vs)) = cache.iter().find(|(i, _)| *i == ins) else { continue };
            let v = &vs[n % vs.len()];
            n += 1;
            // the beat-1 hi-hat a touch louder, the off-beats a touch softer
            let accent = if ins == Instr::HiHat && s % g.steps_per_beat() != 0 { 0.75 } else { 1.0 };
            let (gl, gr) = pan(ins);
            for (k, x) in v.iter().enumerate() {
                let i = start + k;
                if i >= frames {
                    break;
                }
                buf[i * 2] += x * gl * accent * 0.55;
                buf[i * 2 + 1] += x * gr * accent * 0.55;
            }
        }
    }
    let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    if peak > 0.95 {
        let k = 0.95 / peak;
        buf.iter_mut().for_each(|x| *x *= k);
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::builtin_grooves;

    #[test]
    fn renders_four_loops() {
        let g = builtin_grooves()[0].clone();
        let clip = render(&g, 120.0, 4, 44100);
        // 4 bars of 2 s plus 2 s of tail
        assert_eq!(clip.len(), (10.0 * 44100.0) as usize * 2);
        let peak = clip.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.3 && peak <= 0.951);
        // sound on beat 1 of the 4th loop (6 s), silence well after the end
        let at = |s: f64| clip[(s * 44100.0) as usize * 2..(s * 44100.0) as usize * 2 + 2000].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(at(6.0) > 0.2);
        assert!(at(9.9) < 0.01);
        for ins in Instr::ALL {
            let v = voice(ins, 44100, 3);
            assert!(v.iter().all(|x| x.is_finite()) && v.iter().fold(0.0f32, |m, x| m.max(x.abs())) > 0.05, "{ins:?}");
        }
    }
}
