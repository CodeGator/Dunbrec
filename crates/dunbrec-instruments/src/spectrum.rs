//! Spectrum analyser: the frequencies in one signal.
//!
//! The simulator's steps are not evenly spaced, so the signal, joined by
//! straight lines between the simulator's points, is turned into even
//! samples as it arrives. A record of [`POINTS`] samples is windowed
//! (four-term Blackman-Harris) and put through a Fourier transform.
//!
//! The samples are taken [`OVERSAMPLING`] times faster than the highest
//! frequency shown needs twice over, and each is an average of the signal
//! around its time (weighted by a triangle two samples wide), not the value
//! at that instant. So what is far above the screen neither folds back onto
//! it at any size worth seeing, nor is what is on the screen changed: the
//! little the average takes off its upper end is put back.

use std::collections::VecDeque;
use std::f64::consts::TAU;

/// Samples in a record (a power of two, for the transform).
pub const POINTS: usize = 16_384;
/// Samples per cycle at the highest frequency shown, over two.
const OVERSAMPLING: f64 = 10.24;
/// Frequency steps from nothing to the span.
pub const LINES: usize = 800;
/// A new reading is worked out each time this many more samples are in.
const REFRESH: usize = POINTS / 8;
/// The most peaks listed.
pub const PEAKS: usize = 5;
/// Peaks this far below the largest (in volts, as a factor) are not listed.
const PEAK_FLOOR: f64 = 1e-3;
/// A peak is the largest line within this many either side.
const PEAK_REACH: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peak {
    /// Hz.
    pub frequency: f64,
    /// Volts, from the middle of the wave to its crest.
    pub amplitude: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    /// Amplitude (crest, volts) of each line, from 0 Hz to the span.
    pub lines: Vec<f64>,
    /// Hz from one line to the next.
    pub spacing: f64,
    /// The steady part of the signal, which the lines leave out.
    pub dc: f64,
    /// The largest peaks, lowest frequency first.
    pub peaks: Vec<Peak>,
}

#[derive(Debug, Clone)]
pub struct Spectrum {
    /// The highest frequency shown, Hz.
    span: f64,
    samples: VecDeque<f64>,
    /// The simulator's latest point.
    last: Option<(f64, f64)>,
    /// The time of the sample being gathered.
    next: f64,
    /// The average so far of that sample, and of the one after it.
    gathering: [f64; 2],
    /// Samples since the reading was worked out.
    fresh: usize,
    reading: Option<Reading>,
}

impl Default for Spectrum {
    fn default() -> Self {
        Self {
            span: 10e3,
            samples: VecDeque::new(),
            last: None,
            next: 0.0,
            gathering: [0.0; 2],
            fresh: 0,
            reading: None,
        }
    }
}

impl Spectrum {
    pub fn span(&self) -> f64 {
        self.span
    }

    pub fn set_span(&mut self, span: f64) {
        if span > 0.0 && span.is_finite() && span != self.span {
            self.span = span;
            self.clear();
        }
    }

    /// Time between samples: also the longest step the simulation should
    /// take.
    pub fn sample_step(&self) -> f64 {
        1.0 / (2.0 * OVERSAMPLING * self.span)
    }

    /// Simulated time one reading is made from.
    pub fn record(&self) -> f64 {
        POINTS as f64 * self.sample_step()
    }

    /// Hz from one line to the next: frequencies a few of these apart can
    /// be told from each other.
    pub fn spacing(&self) -> f64 {
        1.0 / self.record()
    }

    /// How much of the first record is in, from 0 to 1.
    pub fn gathered(&self) -> f64 {
        self.samples.len() as f64 / POINTS as f64
    }

    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    pub fn clear(&mut self) {
        self.samples.clear();
        self.last = None;
        self.fresh = 0;
        self.reading = None;
    }

    pub fn push(&mut self, t: f64, v: f64) {
        if !v.is_finite() || self.last.is_some_and(|(last, _)| t < last) {
            // Nothing connected, or a new run.
            self.clear();
            if !v.is_finite() {
                return;
            }
        }
        let dt = self.sample_step();
        let Some((mut t0, mut v0)) = self.last.replace((t, v)) else {
            // As if the signal had been at this value before.
            self.next = t;
            self.gathering = [v / 2.0, 0.0];
            return;
        };
        // No more than a record's worth can ever be wanted.
        if t - self.next > self.record() {
            let skip_to = t - self.record();
            v0 += (v - v0) * ((skip_to - t0) / (t - t0));
            t0 = skip_to;
            self.next = skip_to;
            self.gathering = [v0 / 2.0, 0.0];
        }
        // The straight line from the last point to this one, a piece at a
        // time up to each sample's time.
        let slope = if t > t0 { (v - v0) / (t - t0) } else { 0.0 };
        let mut from = t0;
        while from < t {
            let end = self.next + dt;
            let to = t.min(end);
            // How far through the space between two samples each end is, and
            // the signal there and half way.
            let [a, b] = [from, to].map(|x| (x - self.next) / dt);
            let [x, y] = [from, to].map(|x| v0 + slope * (x - t0));
            let (m, middle) = ((a + b) / 2.0, (x + y) / 2.0);
            // Simpson's rule, exact for a straight line times a straight line.
            let width = (b - a) / 6.0;
            let rising = width * (x * a + 4.0 * middle * m + y * b);
            let whole = width * (x + 4.0 * middle + y);
            self.gathering[0] += whole - rising;
            self.gathering[1] += rising;
            if to < end {
                break;
            }
            if self.samples.len() == POINTS {
                self.samples.pop_front();
            }
            self.samples.push_back(self.gathering[0]);
            self.gathering = [self.gathering[1], 0.0];
            self.fresh += 1;
            self.next = end;
            from = to;
        }
    }

    /// Work out a new reading if enough has arrived.
    pub fn update(&mut self) {
        if self.samples.len() < POINTS || (self.reading.is_some() && self.fresh < REFRESH) {
            return;
        }
        self.fresh = 0;
        let samples: Vec<f64> = self.samples.iter().copied().collect();
        self.reading = Some(analyse(&samples, self.spacing()));
    }
}

/// The reading for a record of [`POINTS`] even samples, whose lines are
/// `spacing` Hz apart.
fn analyse(samples: &[f64], spacing: f64) -> Reading {
    let n = samples.len();
    let window: Vec<f64> = (0..n)
        .map(|i| {
            let a = TAU * i as f64 / n as f64;
            0.35875 - 0.48829 * a.cos() + 0.14128 * (2.0 * a).cos() - 0.01168 * (3.0 * a).cos()
        })
        .collect();
    let weight: f64 = window.iter().sum();
    let dc = samples.iter().zip(&window).map(|(v, w)| v * w).sum::<f64>() / weight;
    let mut re: Vec<f64> = samples
        .iter()
        .zip(&window)
        .map(|(v, w)| (v - dc) * w)
        .collect();
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im);
    // One more than is shown, so the last line shown has a neighbour.
    let all: Vec<f64> = (0..=LINES + PEAK_REACH)
        .map(|k| {
            // Put back what averaging the samples took off this frequency:
            // the square of sin(x)/x.
            let x = std::f64::consts::PI * k as f64 / n as f64;
            let kept = if k == 0 { 1.0 } else { (x.sin() / x).powi(2) };
            2.0 * re[k].hypot(im[k]) / weight / kept
        })
        .collect();
    let peaks = peaks(&all, spacing);
    Reading {
        lines: all[..=LINES].to_vec(),
        spacing,
        dc,
        peaks,
    }
}

fn peaks(lines: &[f64], spacing: f64) -> Vec<Peak> {
    let largest = lines
        .iter()
        .take(LINES + 1)
        .skip(2)
        .fold(0.0, |a, &b| f64::max(a, b));
    let floor = (largest * PEAK_FLOOR).max(1e-6);
    let mut found: Vec<Peak> = (2..=LINES)
        .filter(|&k| {
            let here = lines[k];
            let near = &lines[k.saturating_sub(PEAK_REACH)..(k + PEAK_REACH + 1).min(lines.len())];
            here >= floor && here > lines[k - 1] && near.iter().all(|&v| v <= here)
        })
        .map(|k| {
            // The true crest lies between the lines: fit a parabola to the
            // logarithms of the three nearest.
            let [a, b, c] = [k - 1, k, k + 1].map(|i| lines[i].max(1e-12).ln());
            let curve = a - 2.0 * b + c;
            let shift = if curve < 0.0 {
                (0.5 * (a - c) / curve).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            Peak {
                frequency: (k as f64 + shift) * spacing,
                amplitude: (b - 0.25 * (a - c) * shift).exp(),
            }
        })
        .collect();
    found.sort_by(|a, b| b.amplitude.total_cmp(&a.amplitude));
    found.truncate(PEAKS);
    found.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
    found
}

/// In-place radix-2 Fourier transform; the length is a power of two.
fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let (sin, cos) = (-TAU * k as f64 / (2 * half) as f64).sin_cos();
            for a in (k..n).step_by(2 * half) {
                let b = a + half;
                let (tr, ti) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        half *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    /// Feed `signal` at uneven times, as a simulator would, for long enough
    /// to read.
    fn read(span: f64, signal: impl Fn(f64) -> f64) -> Reading {
        let mut s = Spectrum::default();
        s.set_span(span);
        let mut t = 0.0;
        let mut n = 0;
        while s.reading().is_none() {
            t += s.sample_step() * [1.0, 0.3, 0.7, 0.45][n % 4];
            n += 1;
            s.push(t, signal(t));
            s.update();
        }
        s.reading().unwrap().clone()
    }

    #[test]
    fn a_sine_is_one_peak_of_its_own_size_and_frequency() {
        // Both on a line and between two.
        for frequency in [1000.0, 1234.5, 8765.4] {
            let r = read(10e3, |t| 2.5 + 1.5 * (TAU * frequency * t).sin());
            assert_eq!(r.peaks.len(), 1, "{:?}", r.peaks);
            assert_relative_eq!(r.peaks[0].frequency, frequency, max_relative = 1e-3);
            assert_relative_eq!(r.peaks[0].amplitude, 1.5, max_relative = 0.02);
            assert_relative_eq!(r.dc, 2.5, max_relative = 1e-3);
            assert_eq!(r.lines.len(), LINES + 1);
            assert_relative_eq!(r.spacing * LINES as f64, 10e3, max_relative = 1e-9);
        }
    }

    #[test]
    fn a_square_wave_shows_its_odd_harmonics() {
        // The simulator has a point at each end of an edge.
        let mut s = Spectrum::default();
        let mut half = 0;
        while s.reading().is_none() {
            let v = if half % 2 == 0 { 1.0 } else { -1.0 };
            let start = f64::from(half) * 0.5e-3;
            s.push(start + 1e-9, v);
            s.push(start + 0.5e-3, v);
            s.update();
            half += 1;
        }
        let r = s.reading().unwrap();
        assert_eq!(r.peaks.len(), PEAKS, "{:?}", r.peaks);
        for (peak, harmonic) in r.peaks.iter().zip([1.0, 3.0, 5.0, 7.0, 9.0]) {
            assert_relative_eq!(peak.frequency, 1e3 * harmonic, max_relative = 5e-3);
            let ideal = 4.0 / (std::f64::consts::PI * harmonic);
            assert_relative_eq!(peak.amplitude, ideal, max_relative = 0.05);
        }
        // Nothing worth seeing between them: every line away from an odd
        // harmonic is 60 dB or more below the largest.
        let between = r
            .lines
            .iter()
            .enumerate()
            .filter(|(k, _)| {
                let khz = *k as f64 * r.spacing / 1e3;
                let nearest = 2.0 * (khz / 2.0).floor() + 1.0;
                (khz - nearest).abs() > 0.15
            })
            .fold(0.0, |a, (_, &v)| f64::max(a, v));
        assert!(between < 1.3e-3, "{between}");
    }

    #[test]
    fn a_sine_near_the_top_of_the_screen_keeps_its_size() {
        let r = read(10e3, |t| (TAU * 9_900.0 * t).sin());
        assert_relative_eq!(r.peaks[0].amplitude, 1.0, max_relative = 0.01);
    }

    #[test]
    fn nothing_but_a_steady_voltage_has_no_peaks() {
        let r = read(1e3, |_| 5.0);
        assert!(r.peaks.is_empty(), "{:?}", r.peaks);
        assert_relative_eq!(r.dc, 5.0, max_relative = 1e-9);
    }

    #[test]
    fn a_new_run_a_new_span_and_a_lost_probe_start_again() {
        let mut s = Spectrum::default();
        let record = s.record();
        let fill = |s: &mut Spectrum| {
            s.push(0.0, 1.0);
            s.push(record * 1.5, 1.0);
            s.push(record * 3.0, 1.0);
            s.update();
        };
        fill(&mut s);
        assert!(s.reading().is_some());
        assert_relative_eq!(s.gathered(), 1.0);
        s.push(0.0, 1.0);
        assert!(s.reading().is_none() && s.gathered() < 0.01);
        fill(&mut s);
        s.set_span(2e3);
        assert!(s.reading().is_none() && s.gathered() == 0.0);
        fill(&mut s);
        s.push(record * 4.0, f64::NAN);
        assert!(s.reading().is_none() && s.gathered() == 0.0);
    }
}
