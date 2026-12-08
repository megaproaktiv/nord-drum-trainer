use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub struct Song {
    /// interleaved stereo
    pub samples: Vec<f32>,
    pub rate: u32,
}

impl Song {
    pub fn frames(&self) -> usize {
        self.samples.len() / 2
    }
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / self.rate as f64
    }
    pub fn peaks(&self, bins: usize) -> Vec<f32> {
        let n = self.frames();
        if n == 0 {
            return vec![0.0; bins];
        }
        let per = (n / bins).max(1);
        (0..bins)
            .map(|b| {
                let start = b * per;
                let end = ((b + 1) * per).min(n);
                let mut m = 0.0f32;
                let mut i = start;
                while i < end {
                    m = m.max(self.samples[i * 2].abs()).max(self.samples[i * 2 + 1].abs());
                    i += 4;
                }
                m
            })
            .collect()
    }
}

pub fn decode(path: &Path) -> Result<Song, String> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let file = std::fs::File::open(path).map_err(|e| format!("Cannot open file: {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let probed = symphonia::default::get_probe()
        .format(&hint, mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("Unsupported file: {e}"))?;
    let mut format = probed.format;
    let track = format
        .default_track()
        .ok_or_else(|| "No audio track".to_string())?;
    let track_id = track.id;
    let mut rate = track.codec_params.sample_rate.unwrap_or(44100);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("No decoder: {e}"))?;
    let mut samples: Vec<f32> = Vec::new();
    let mut sb: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(_)) => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("Read error: {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                let spec = *buf.spec();
                rate = spec.rate;
                let ch = spec.channels.count().max(1);
                let need = buf.capacity() as u64;
                if sb.as_ref().map(|b| b.capacity() as u64) != Some(need * ch as u64) {
                    sb = Some(SampleBuffer::<f32>::new(need, spec));
                }
                let b = sb.as_mut().unwrap();
                b.copy_interleaved_ref(buf);
                for fr in b.samples().chunks(ch) {
                    let l = fr[0];
                    let r = if ch > 1 { fr[1] } else { fr[0] };
                    samples.push(l);
                    samples.push(r);
                }
            }
            Err(Error::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }
    if samples.is_empty() {
        return Err("The file has no audio".into());
    }
    Ok(Song { samples, rate })
}

/// Plays the song slower or faster without changing its pitch (overlap-add of short
/// Hann-windowed grains, each one lined up with the previous one by cross-correlation).
pub struct Stretch {
    w: usize,
    hop: usize,
    win: Vec<f32>,
    /// (source start in song seconds, age in output samples); age >= w means idle
    grains: [(f64, usize); 2],
    count: usize,
    last_src: f64,
    reset: bool,
}

impl Stretch {
    fn new(out_rate: u32) -> Stretch {
        let w = (((out_rate as f64 * 0.046) as usize) / 2 * 2).clamp(256, 8192);
        let win = (0..w).map(|k| 0.5 - 0.5 * (std::f32::consts::TAU * k as f32 / w as f32).cos()).collect();
        Stretch { w, hop: w / 2, win, grains: [(0.0, w), (0.0, w)], count: 0, last_src: 0.0, reset: true }
    }

    /// One stereo output sample of the song at song time `t`, playing at `speed`.
    fn next(&mut self, song: &Song, t: f64, speed: f64, out_rate: f64) -> (f32, f32) {
        let step = 1.0 / out_rate;
        // line the middle of each grain up with the transport
        let target = t - (self.w as f64 / 2.0) * (1.0 - speed) * step;
        if self.reset {
            self.reset = false;
            let back = target - self.hop as f64 * step;
            self.grains = [(back, self.hop), (0.0, self.w)];
            self.last_src = back;
            self.count = self.hop;
        }
        if self.count >= self.hop {
            let natural = self.last_src + self.hop as f64 * step;
            let src = if (natural - target).abs() < 1e-7 { natural } else { best_match(song, natural, target) };
            let slot = if self.grains[0].1 >= self.grains[1].1 { 0 } else { 1 };
            self.grains[slot] = (src, 0);
            self.last_src = src;
            self.count = 0;
        }
        self.count += 1;
        let (mut l, mut r) = (0.0f32, 0.0f32);
        for g in self.grains.iter_mut() {
            if g.1 < self.w {
                let wv = self.win[g.1];
                let (a, b) = read(song, g.0 + g.1 as f64 * step);
                l += a * wv;
                r += b * wv;
                g.1 += 1;
            }
        }
        (l, r)
    }
}

/// Song sample at song time `t` (linear interpolation, silence outside the song).
fn read(song: &Song, t: f64) -> (f32, f32) {
    if t < 0.0 {
        return (0.0, 0.0);
    }
    let pos = t * song.rate as f64;
    let i = pos as usize;
    if i + 1 >= song.frames() {
        return (0.0, 0.0);
    }
    let f = (pos - i as f64) as f32;
    let a = &song.samples[i * 2..i * 2 + 4];
    (a[0] + (a[2] - a[0]) * f, a[1] + (a[3] - a[1]) * f)
}

/// Start (in song seconds) near `target` whose sound best continues the grain that would
/// naturally follow at `natural`.
fn best_match(song: &Song, natural: f64, target: f64) -> f64 {
    let sr = song.rate as f64;
    let n = song.frames() as i64;
    let mono = |i: i64| -> f32 {
        if i < 0 || i >= n {
            0.0
        } else {
            let k = i as usize * 2;
            song.samples[k] + song.samples[k + 1]
        }
    };
    let n0 = (natural * sr) as i64;
    let t0 = (target * sr) as i64;
    let span = (0.012 * sr) as i64;
    let len = (0.02 * sr) as i64;
    let mut best = (f32::MIN, 0i64);
    let mut d = -span;
    while d <= span {
        let (mut c, mut e) = (0.0f32, 1e-6f32);
        let mut k = 0;
        while k < len {
            let b = mono(t0 + d + k);
            c += mono(n0 + k) * b;
            e += b * b;
            k += 3;
        }
        let score = c / e.sqrt();
        if score > best.0 {
            best = (score, d);
        }
        d += 2;
    }
    (t0 + best.1) as f64 / sr
}

pub struct Shared {
    pub song: Option<Arc<Song>>,
    pub playing: bool,
    /// transport time in seconds (0 = start of song)
    pub t: f64,
    pub song_on: bool,
    pub song_vol: f32,
    pub click_on: bool,
    pub click_vol: f32,
    pub bpm: f64,
    pub click_origin: f64,
    pub beats_per_bar: i64,
    pub stamp_t: f64,
    pub stamp_inst: Instant,
    pub buf_secs: f64,
    /// playback speed of the song and the whole transport (1.0 = normal)
    pub speed: f64,
    stretch: Stretch,
    /// a one-shot stereo clip at the output rate (the groove preview), mixed on top
    clip: Option<Arc<Vec<f32>>>,
    clip_pos: usize,
    clip_t: f64,
    clip_started: Instant,
    buf_real: f64,
    last_beat: i64,
    click_env: f32,
    click_freq: f32,
    click_phase: f32,
}

pub struct Engine {
    pub shared: Arc<Mutex<Shared>>,
    _stream: Option<cpal::Stream>,
    #[allow(dead_code)]
    pub rate: u32,
    pub error: Option<String>,
}

impl Engine {
    pub fn new(open_device: bool) -> Engine {
        let shared = Arc::new(Mutex::new(Shared {
            song: None,
            playing: false,
            t: 0.0,
            song_on: true,
            song_vol: 0.8,
            click_on: true,
            click_vol: 0.6,
            bpm: 100.0,
            click_origin: 0.0,
            beats_per_bar: 4,
            stamp_t: 0.0,
            stamp_inst: Instant::now(),
            buf_secs: 0.0,
            speed: 1.0,
            stretch: Stretch::new(44100),
            clip: None,
            clip_pos: 0,
            clip_t: 0.0,
            clip_started: Instant::now(),
            buf_real: 0.0,
            last_beat: i64::MIN,
            click_env: 0.0,
            click_freq: 1000.0,
            click_phase: 0.0,
        }));
        if !open_device {
            return Engine { shared, _stream: None, rate: 44100, error: Some("Audio off".into()) };
        }
        match Self::open(shared.clone()) {
            Ok((stream, rate)) => Engine { shared, _stream: Some(stream), rate, error: None },
            Err(e) => Engine { shared, _stream: None, rate: 44100, error: Some(e) },
        }
    }

    fn open(shared: Arc<Mutex<Shared>>) -> Result<(cpal::Stream, u32), String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "No sound output found".to_string())?;
        let cfg = device.default_output_config().map_err(|e| e.to_string())?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(format!("Unsupported sound format {:?}", cfg.sample_format()));
        }
        let rate = cfg.sample_rate().0;
        if let Ok(mut s) = shared.lock() {
            s.stretch = Stretch::new(rate);
        }
        let ch = cfg.channels() as usize;
        let config: cpal::StreamConfig = cfg.into();
        let dt = 1.0 / rate as f64;
        let decay = (-1.0f32 / (0.018 * rate as f32)).exp();
        let stream = device
            .build_output_stream(
                &config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    let mut s = match shared.lock() {
                        Ok(s) => s,
                        Err(_) => {
                            data.iter_mut().for_each(|x| *x = 0.0);
                            return;
                        }
                    };
                    let song = s.song.clone();
                    let clip = s.clip.clone();
                    let frames = data.len() / ch.max(1);
                    for frame in data.chunks_mut(ch.max(1)) {
                        let mut l = 0.0f32;
                        let mut r = 0.0f32;
                        if s.playing {
                            let t = s.t;
                            if s.song_on {
                                if let Some(song) = &song {
                                    let speed = s.speed;
                                    let (a, b) = s.stretch.next(song, t, speed, rate as f64);
                                    l += a * s.song_vol;
                                    r += b * s.song_vol;
                                }
                            }
                            if s.bpm > 1.0 {
                                let beat_f = (t - s.click_origin) / (60.0 / s.bpm);
                                let b = beat_f.floor() as i64;
                                if b != s.last_beat {
                                    s.last_beat = b;
                                    if s.click_on {
                                        s.click_env = 1.0;
                                        s.click_phase = 0.0;
                                        s.click_freq = if b.rem_euclid(s.beats_per_bar) == 0 {
                                            1760.0
                                        } else {
                                            1175.0
                                        };
                                    }
                                }
                            }
                            if s.click_env > 0.0005 {
                                let v = (s.click_phase * std::f32::consts::TAU).sin()
                                    * s.click_env
                                    * s.click_vol;
                                s.click_phase += s.click_freq / rate as f32;
                                if s.click_phase > 1.0 {
                                    s.click_phase -= 1.0;
                                }
                                s.click_env *= decay;
                                l += v;
                                r += v;
                            }
                            s.t += dt * s.speed;
                        }
                        if let Some(c) = &clip {
                            let p = s.clip_pos;
                            if p * 2 + 1 < c.len() {
                                l += c[p * 2];
                                r += c[p * 2 + 1];
                                s.clip_pos = p + 1;
                            }
                        }
                        if ch >= 2 {
                            frame[0] = l.clamp(-1.0, 1.0);
                            frame[1] = r.clamp(-1.0, 1.0);
                            for x in frame.iter_mut().skip(2) {
                                *x = 0.0;
                            }
                        } else if ch == 1 {
                            frame[0] = ((l + r) * 0.5).clamp(-1.0, 1.0);
                        }
                    }
                    s.stamp_t = s.t;
                    s.stamp_inst = Instant::now();
                    s.buf_secs = frames as f64 * dt * s.speed;
                    s.buf_real = frames as f64 * dt;
                    if let Some(c) = &clip {
                        s.clip_t = s.clip_pos as f64 * dt;
                        if s.clip_pos * 2 + 1 >= c.len() {
                            s.clip = None;
                        }
                    }
                },
                |e| eprintln!("audio error: {e}"),
                None,
            )
            .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok((stream, rate))
    }

    /// Play a stereo clip (interleaved, at `self.rate`) once, on top of everything else.
    pub fn play_clip(&self, clip: Arc<Vec<f32>>) {
        let mut s = self.shared.lock().unwrap();
        s.clip = Some(clip);
        s.clip_pos = 0;
        s.clip_t = 0.0;
        s.buf_real = 0.0;
        s.clip_started = Instant::now();
    }

    pub fn stop_clip(&self) {
        self.shared.lock().unwrap().clip = None;
    }

    /// Seconds into the clip that are audible now, or None when no clip is playing.
    pub fn clip_time(&self) -> Option<f64> {
        let s = self.shared.lock().unwrap();
        let c = s.clip.as_ref()?;
        let len = c.len() as f64 / 2.0 / self.rate as f64;
        if self._stream.is_none() {
            let t = s.clip_started.elapsed().as_secs_f64();
            return (t < len).then_some(t);
        }
        let since = Instant::now().saturating_duration_since(s.stamp_inst).as_secs_f64().min(0.25);
        Some((s.clip_t - s.buf_real + since).clamp(0.0, len))
    }

    pub fn set_song(&self, song: Option<Arc<Song>>) {
        let mut s = self.shared.lock().unwrap();
        s.song = song;
    }

    /// Start the transport at time `t0` (seconds of song time).
    pub fn start(&self, t0: f64, bpm: f64, origin: f64, song_on: bool, click_on: bool) {
        let mut s = self.shared.lock().unwrap();
        s.t = t0;
        s.stamp_t = t0;
        s.stamp_inst = Instant::now();
        s.buf_secs = 0.0;
        s.bpm = bpm;
        s.click_origin = origin;
        s.song_on = song_on;
        s.click_on = click_on;
        s.speed = 1.0;
        s.stretch.reset = true;
        let beat_f = (t0 - origin) / (60.0 / bpm.max(1.0));
        // click immediately when starting exactly on a beat
        s.last_beat = if (beat_f - beat_f.round()).abs() < 1e-6 {
            beat_f.round() as i64 - 1
        } else {
            beat_f.floor() as i64
        };
        s.playing = true;
    }

    /// Play the song (and the click and the notes with it) slower or faster; the pitch stays.
    pub fn set_speed(&self, speed: f64) {
        let mut s = self.shared.lock().unwrap();
        let speed = speed.clamp(0.25, 2.0);
        if (s.speed - speed).abs() > 1e-9 && self._stream.is_none() {
            // wall-clock transport: re-stamp so the clock stays continuous
            // (with a sound device the next buffer re-stamps it anyway)
            let now = Instant::now();
            let since = (now - s.stamp_inst).as_secs_f64().min(0.25);
            let cur = s.stamp_t + since * s.speed;
            s.stamp_t = cur;
            s.stamp_inst = now;
        }
        s.speed = speed;
    }

    pub fn set_beats_per_bar(&self, n: usize) {
        self.shared.lock().unwrap().beats_per_bar = n.max(1) as i64;
    }

    pub fn stop(&self) {
        let mut s = self.shared.lock().unwrap();
        s.playing = false;
        s.click_env = 0.0;
    }

    pub fn seek(&self, t: f64) {
        let mut s = self.shared.lock().unwrap();
        s.t = t;
        s.stamp_t = t;
        s.stamp_inst = Instant::now();
        s.buf_secs = 0.0;
        s.last_beat = i64::MIN;
        s.stretch.reset = true;
    }

    pub fn update_live(&self, bpm: f64, origin: f64, song_on: bool, click_on: bool, song_vol: f32, click_vol: f32) {
        let mut s = self.shared.lock().unwrap();
        s.bpm = bpm;
        s.click_origin = origin;
        s.song_on = song_on;
        s.click_on = click_on;
        s.song_vol = song_vol;
        s.click_vol = click_vol;
    }

    /// Song time that is audible right now.
    pub fn time(&self) -> f64 {
        self.time_at(Instant::now())
    }

    /// Song time that was audible at `at`.
    pub fn time_at(&self, at: Instant) -> f64 {
        let s = self.shared.lock().unwrap();
        if !s.playing {
            return s.t;
        }
        let since = if at >= s.stamp_inst {
            (at - s.stamp_inst).as_secs_f64().min(0.25)
        } else {
            -(s.stamp_inst - at).as_secs_f64()
        };
        if self._stream.is_none() {
            // no sound device: run on the wall clock
            return s.stamp_t + since * s.speed;
        }
        s.stamp_t - s.buf_secs + since * s.speed
    }

    /// Without a sound device, advance the transport from the wall clock.
    pub fn tick_without_device(&self) {
        if self._stream.is_some() {
            return;
        }
        let mut s = self.shared.lock().unwrap();
        if s.playing {
            let now = Instant::now();
            let d = (now - s.stamp_inst).as_secs_f64();
            s.t = s.stamp_t + d * s.speed;
            s.stamp_t = s.t;
            s.stamp_inst = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, secs: f32) -> Song {
        let rate = 44100;
        let n = (secs * rate as f32) as usize;
        let mut samples = Vec::with_capacity(n * 2);
        for i in 0..n {
            let v = (std::f32::consts::TAU * freq * i as f32 / rate as f32).sin() * 0.5;
            samples.push(v);
            samples.push(v);
        }
        Song { samples, rate }
    }

    fn render(song: &Song, speed: f64, secs: f64) -> Vec<f32> {
        let mut st = Stretch::new(44100);
        let dt = 1.0 / 44100.0;
        let mut t = 0.5;
        let mut out = Vec::new();
        for _ in 0..(secs * 44100.0) as usize {
            out.push(st.next(song, t, speed, 44100.0).0);
            t += dt * speed;
        }
        out
    }

    #[test]
    fn normal_speed_is_unchanged() {
        let song = sine(440.0, 3.0);
        let out = render(&song, 1.0, 1.0);
        let start = (0.5 * 44100.0) as usize;
        let err = out.iter().enumerate().map(|(i, v)| (v - song.samples[(start + i) * 2]).abs()).fold(0.0f32, f32::max);
        assert!(err < 1e-3, "max error {err}");
    }

    #[test]
    fn slow_speed_keeps_pitch_and_level() {
        let song = sine(440.0, 4.0);
        for speed in [0.5, 0.75, 1.2] {
            let out = render(&song, speed, 2.0);
            let crossings = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f64 / 2.0;
            assert!((crossings - 440.0).abs() < 8.0, "speed {speed}: {crossings} Hz");
            // no dips: the level stays near the sine's peak in every 20 ms window
            for chunk in out.chunks(882) {
                let peak = chunk.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(peak > 0.4, "speed {speed}: level dropped to {peak}");
            }
        }
    }
}
