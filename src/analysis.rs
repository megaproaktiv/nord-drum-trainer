//! Tempo (BPM) and first-beat detection from the decoded song.
use crate::audio::Song;

pub struct TempoResult {
    pub bpm: f32,
    /// time of the first beat (seconds)
    pub first_beat: f32,
    /// 0..1, how clearly the beat stood out
    pub confidence: f32,
}

pub fn detect(song: &Song) -> TempoResult {
    let rate = song.rate as f64;
    let hop = (rate / 200.0).round() as usize; // ~200 frames per second
    let win = hop * 2;
    let fps = rate / hop as f64;
    let n_frames = song.frames();
    let total = n_frames / hop;
    if total < 400 {
        return TempoResult { bpm: 100.0, first_beat: 0.0, confidence: 0.0 };
    }

    // Onset strength: rise of log energy in a low band and a high band.
    let mut low = Vec::with_capacity(total);
    let mut high = Vec::with_capacity(total);
    let mut lp = 0.0f32;
    let mut prev = 0.0f32;
    let alpha = (1.0 - (-2.0 * std::f64::consts::PI * 150.0 / rate).exp()) as f32;
    let mut mono = Vec::with_capacity(n_frames);
    for i in 0..n_frames {
        mono.push((song.samples[i * 2] + song.samples[i * 2 + 1]) * 0.5);
    }
    let mut lows = vec![0.0f32; n_frames];
    let mut highs = vec![0.0f32; n_frames];
    for i in 0..n_frames {
        let x = mono[i];
        lp += alpha * (x - lp);
        lows[i] = lp;
        highs[i] = x - prev;
        prev = x;
    }
    for f in 0..total {
        let s = f * hop;
        let e = (s + win).min(n_frames);
        let mut el = 0.0f32;
        let mut eh = 0.0f32;
        for i in s..e {
            el += lows[i] * lows[i];
            eh += highs[i] * highs[i];
        }
        low.push((1.0 + 1000.0 * el).ln());
        high.push((1.0 + 1000.0 * eh).ln());
    }
    let mut onset = vec![0.0f32; total];
    for f in 1..total {
        let a = (low[f] - low[f - 1]).max(0.0);
        let b = (high[f] - high[f - 1]).max(0.0);
        onset[f] = a + b;
    }
    // remove local average and keep the peaks
    let avg_len = (fps * 0.4) as usize;
    let mut cum = vec![0.0f64; total + 1];
    for f in 0..total {
        cum[f + 1] = cum[f] + onset[f] as f64;
    }
    let o: Vec<f32> = (0..total)
        .map(|f| {
            let a = f.saturating_sub(avg_len);
            let b = (f + avg_len).min(total);
            let m = (cum[b] - cum[a]) / (b - a) as f64;
            (onset[f] as f64 - m).max(0.0) as f32
        })
        .collect();

    // Autocorrelation over 60..190 BPM, weighted towards common tempos.
    let lag_of = |bpm: f64| fps * 60.0 / bpm;
    let lag_min = lag_of(190.0).floor() as usize;
    let lag_max = (lag_of(60.0).ceil() as usize).min(total / 3);
    let ac = |lag: usize| -> f64 {
        let mut s = 0.0f64;
        for f in 0..total - lag {
            s += (o[f] * o[f + lag]) as f64;
        }
        s
    };
    let mut acs = vec![0.0f64; lag_max * 2 + 2];
    for lag in lag_min..=(lag_max * 2).min(total - 1) {
        acs[lag] = ac(lag);
    }
    let mut best = (0.0f64, 100.0f64);
    for lag in lag_min..=lag_max {
        let bpm = fps * 60.0 / lag as f64;
        let w = (-0.5 * ((bpm / 115.0).log2() / 0.7).powi(2)).exp();
        let score = w * (acs[lag] + 0.5 * acs.get(lag * 2).copied().unwrap_or(0.0));
        if score > best.0 {
            best = (score, bpm);
        }
    }
    let coarse = best.1;

    // Refine tempo and find the beat phase with a phase histogram over the whole song.
    let peaks: Vec<(f64, f32)> = (0..total)
        .filter(|&f| o[f] > 0.0)
        .map(|f| (f as f64 / fps, o[f]))
        .collect();
    let bins = 160usize;
    // (peak height, beat phase in seconds, certainty) for one candidate tempo
    let score = |b: f64| -> (f64, f64, f64) {
        let period = 60.0 / b;
        let mut hist = vec![0.0f64; bins];
        let mut sum = 0.0f64;
        for &(t, v) in &peaks {
            let ph = (t / period).fract();
            hist[((ph * bins as f64) as usize).min(bins - 1)] += v as f64;
            sum += v as f64;
        }
        let sm: Vec<f64> = (0..bins)
            .map(|i| {
                hist[(i + bins - 2) % bins] * 0.1
                    + hist[(i + bins - 1) % bins] * 0.2
                    + hist[i] * 0.4
                    + hist[(i + 1) % bins] * 0.2
                    + hist[(i + 2) % bins] * 0.1
            })
            .collect();
        let (bi, bv) = sm
            .iter()
            .enumerate()
            .fold((0, 0.0f64), |acc, (i, &v)| if v > acc.1 { (i, v) } else { acc });
        // sub-bin peak position
        let l = sm[(bi + bins - 1) % bins];
        let r = sm[(bi + 1) % bins];
        let den = l - 2.0 * bv + r;
        let shift = if den.abs() > 1e-12 { (0.5 * (l - r) / den).clamp(-0.5, 0.5) } else { 0.0 };
        let ph = ((bi as f64 + 0.5 + shift) / bins as f64).rem_euclid(1.0) * period;
        let conf = if sum > 0.0 { bv / sum * bins as f64 / 16.0 } else { 0.0 };
        (bv, ph, conf)
    };
    let mut best_fine = (0.0f64, coarse, 0.0f64, 0.0f64);
    let mut b = coarse - 2.0;
    while b <= coarse + 2.0 {
        let (bv, ph, conf) = score(b);
        if bv > best_fine.0 {
            best_fine = (bv, b, ph, conf);
        }
        b += 0.02;
    }
    // second pass: 0.002 BPM steps so the click stays on the beat to the end of the song
    let centre = best_fine.1;
    let mut b = centre - 0.03;
    while b <= centre + 0.03 {
        let (bv, ph, conf) = score(b);
        if bv > best_fine.0 {
            best_fine = (bv, b, ph, conf);
        }
        b += 0.002;
    }
    let bpm = best_fine.1;
    let mut first = best_fine.2;
    // first strong beat after the intro silence
    let period = 60.0 / bpm;
    let loud_start = (0..total)
        .find(|&f| low[f] > 0.05 || high[f] > 0.05)
        .map(|f| f as f64 / fps)
        .unwrap_or(0.0);
    while first + period <= loud_start {
        first += period;
    }
    let (bpm, first) = refine(song, bpm, first);
    let period = 60.0 / bpm;
    let mut first = first;
    // earliest beat once the music has started
    while first - period >= loud_start - 0.05 {
        first -= period;
    }
    while first < 0.0 {
        first += period;
    }
    TempoResult {
        bpm: ((bpm * 100.0).round() / 100.0) as f32,
        first_beat: first as f32,
        confidence: best_fine.3.clamp(0.0, 1.0) as f32,
    }
}

fn low_envelope(song: &Song) -> (Vec<f32>, f64) {
    let rate = song.rate as f64;
    let hop = (rate / 400.0).round() as usize;
    let win = (rate * 0.020) as usize;
    let n = song.frames();
    // two-pole low-pass around 110 Hz (kick drum and bass)
    let a = (1.0 - (-2.0 * std::f64::consts::PI * 110.0 / rate).exp()) as f32;
    let (mut l1, mut l2) = (0.0f32, 0.0f32);
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0f64);
    for i in 0..n {
        let x = (song.samples[i * 2] + song.samples[i * 2 + 1]) * 0.5;
        l1 += a * (x - l1);
        l2 += a * (l1 - l2);
        let last = *cum.last().unwrap();
        cum.push(last + (l2 * l2) as f64);
    }
    let frames = n.saturating_sub(win) / hop;
    let env: Vec<f32> = (0..frames)
        .map(|f| {
            let s = f * hop;
            (1.0 + 1000.0 * (cum[s + win] - cum[s])).ln() as f32
        })
        .collect();
    let gap = (win / hop).max(1);
    let mut on = vec![0.0f32; env.len()];
    for f in gap..env.len() {
        on[f] = (env[f] - env[f - gap]).max(0.0);
    }
    // keep only clear peaks: above the local average, and the local maximum
    let avg_len = 120usize;
    let mut c2 = vec![0.0f64; on.len() + 1];
    for f in 0..on.len() {
        c2[f + 1] = c2[f] + on[f] as f64;
    }
    let mut peaks = vec![0.0f32; on.len()];
    for f in 1..on.len().saturating_sub(1) {
        let lo = f.saturating_sub(avg_len);
        let hi = (f + avg_len).min(on.len());
        let m = (c2[hi] - c2[lo]) / (hi - lo) as f64;
        let v = on[f] as f64 - 1.5 * m;
        let lo2 = f.saturating_sub(gap * 2);
        let hi2 = (f + gap * 2).min(on.len() - 1);
        let is_max = (lo2..=hi2).all(|g| on[g] <= on[f]);
        if v > 0.0 && is_max {
            peaks[f] = v as f32;
        }
    }
    // the window looks ahead: a rise shows up when the window starts to cover it,
    // so report each peak at the end of the window's first half
    let shift = gap / 2;
    let mut out = vec![0.0f32; peaks.len()];
    for f in 0..peaks.len() {
        if peaks[f] > 0.0 && f + shift < out.len() {
            out[f + shift] = peaks[f];
        }
    }
    (out, rate / hop as f64)
}

/// Average offset (s) of low-end onsets from the beat grid between `from` and `to`,
/// and how clearly they agree (0..1).
fn grid_offset(on: &[f32], fps: f64, bpm: f64, first: f64, from: f64, to: f64) -> (f64, f64) {
    let period = 60.0 / bpm;
    let (mut sx, mut sy, mut w) = (0.0f64, 0.0f64, 0.0f64);
    let a = ((from * fps).max(1.0)) as usize;
    let b = ((to * fps) as usize).min(on.len());
    for (f, &v) in on.iter().enumerate().take(b).skip(a) {
        let t = f as f64 / fps;
        let ph = ((t - first) / period).rem_euclid(1.0) * std::f64::consts::TAU;
        sx += v as f64 * ph.cos();
        sy += v as f64 * ph.sin();
        w += v as f64;
    }
    if w <= 0.0 {
        return (0.0, 0.0);
    }
    (sy.atan2(sx) / std::f64::consts::TAU * period, (sx * sx + sy * sy).sqrt() / w)
}

/// Fine-tune tempo and first beat so the grid follows the bass drum over the whole song:
/// measure the offset every 20 seconds and fit a straight line through it.
pub fn refine(song: &Song, bpm: f64, first: f64) -> (f64, f64) {
    let (on, fps) = low_envelope(song);
    let period = 60.0 / bpm;
    let dur = song.duration();
    let mut pts: Vec<(f64, f64, f64)> = Vec::new(); // (time, offset, weight)
    let mut prev: Option<f64> = None;
    let mut t = first.max(0.0);
    while t + 20.0 <= dur {
        let (off, strength) = grid_offset(&on, fps, bpm, first, t, t + 20.0);
        if strength > 0.15 {
            // keep offsets continuous (no jumps of a whole beat)
            let mut o = off;
            if let Some(p) = prev {
                while o - p > period / 2.0 {
                    o -= period;
                }
                while p - o > period / 2.0 {
                    o += period;
                }
            }
            prev = Some(o);
            pts.push((t + 10.0, o, strength));
        }
        t += 20.0;
    }
    if pts.len() < 3 {
        return (bpm, first);
    }
    let sw: f64 = pts.iter().map(|p| p.2).sum();
    let mt = pts.iter().map(|p| p.0 * p.2).sum::<f64>() / sw;
    let mo = pts.iter().map(|p| p.1 * p.2).sum::<f64>() / sw;
    let mut num = 0.0;
    let mut den = 0.0;
    for p in &pts {
        num += p.2 * (p.0 - mt) * (p.1 - mo);
        den += p.2 * (p.0 - mt) * (p.0 - mt);
    }
    let slope = if den > 0.0 { num / den } else { 0.0 };
    if slope.abs() > 0.003 {
        return (bpm, first); // not a steady tempo: leave it
    }
    let off_at_first = mo + slope * (first - mt);
    let new_bpm = bpm / (1.0 + slope);
    let mut new_first = first + off_at_first;
    let new_period = 60.0 / new_bpm;
    while new_first < 0.0 {
        new_first += new_period;
    }
    (new_bpm, new_first)
}

/// For checking: grid offset (ms) against the bass drum in the first and last minute.
pub fn drift_check(song: &Song, bpm: f64, first: f64) -> (f64, f64) {
    let (on, fps) = low_envelope(song);
    let dur = song.duration();
    let a = grid_offset(&on, fps, bpm, first, first, first + 60.0).0 * 1000.0;
    let b = grid_offset(&on, fps, bpm, first, (dur - 70.0).max(0.0), dur - 10.0).0 * 1000.0;
    (a, b)
}
