//! What reaches each earphone of a running circuit, which the canvas shows
//! beside it: there is no sound, so the strength of the audio and its pitch
//! say which station a radio has found.

use std::collections::{HashMap, VecDeque};

use dunbrec_core::units::format_value;
use dunbrec_core::{ComponentId, ComponentKind, Netlist, NodeId};
use dunbrec_sim::Sample;

/// The stretch of simulated time that is judged (s): two cycles of 200 Hz.
const WINDOW: f64 = 10e-3;
/// How often a point is kept (s).
const SPACING: f64 = 20e-6;
/// What is above this frequency is not heard here (Hz): the carrier left on
/// an earphone is not part of the sound.
const CUT_OFF: f64 = 8e3;
/// Less than this is shown as nothing (V RMS).
pub(crate) const LEAST_LEVEL: f64 = 1e-3;

/// What one earphone is receiving.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Heard {
    /// Strength of the changing voltage across it (V RMS).
    pub level: f64,
    /// The pitch of it (Hz), if enough cycles are there to tell.
    pub frequency: Option<f64>,
}

/// What the canvas writes beside an earphone.
pub(crate) fn describe(heard: &Heard) -> String {
    if heard.level < LEAST_LEVEL {
        return "silent".into();
    }
    let level = format_value(rounded(heard.level), "V");
    match heard.frequency {
        Some(pitch) => format!("{} tone, {level}", format_value(rounded(pitch), "Hz")),
        None => level,
    }
}

/// To two figures, so that what is shown holds still.
fn rounded(value: f64) -> f64 {
    if value <= 0.0 {
        return value;
    }
    let unit = 10f64.powf(value.log10().floor() - 1.0);
    (value / unit).round() * unit
}

/// One earphone being followed.
#[derive(Debug)]
struct Ear {
    component: ComponentId,
    nodes: (NodeId, NodeId),
    /// The two stages of the filter, and when they were last fed.
    filtered: (f64, f64),
    time: Option<f64>,
    /// (time, filtered voltage), oldest first.
    past: VecDeque<(f64, f64)>,
}

impl Ear {
    fn add(&mut self, time: f64, volts: f64) {
        let step = match self.time {
            Some(last) if time >= last => time - last,
            // The first point, or a run begun again.
            _ => {
                self.filtered = (volts, volts);
                self.past.clear();
                0.0
            }
        };
        self.time = Some(time);
        let weight = step / (step + 1.0 / (std::f64::consts::TAU * CUT_OFF));
        let (first, second) = &mut self.filtered;
        *first += weight * (volts - *first);
        *second += weight * (*first - *second);
        let value = *second;
        if self.past.back().is_none_or(|p| time - p.0 >= SPACING) {
            self.past.push_back((time, value));
        }
        while self.past.front().is_some_and(|p| p.0 < time - WINDOW) {
            self.past.pop_front();
        }
    }

    /// What it receives, once a whole window has been seen.
    fn heard(&self) -> Option<Heard> {
        let (first, last) = (self.past.front()?, self.past.back()?);
        if last.0 - first.0 < 0.9 * WINDOW {
            return None;
        }
        let count = self.past.len() as f64;
        let mean = self.past.iter().map(|p| p.1).sum::<f64>() / count;
        let square = self.past.iter().map(|p| (p.1 - mean).powi(2));
        let level = (square.sum::<f64>() / count).sqrt();
        // Rising crossings of the average, counted only after the signal has
        // been well below it, so that ripple is not taken for the tone.
        let mut low = false;
        let mut crossings = Vec::new();
        for &(time, value) in &self.past {
            if value < mean - 0.5 * level {
                low = true;
            } else if low && value > mean + 0.5 * level {
                low = false;
                crossings.push(time);
            }
        }
        let frequency = match crossings.as_slice() {
            [from, .., to] => Some((crossings.len() - 1) as f64 / (to - from)),
            _ => None,
        };
        Some(Heard { level, frequency })
    }
}

#[derive(Debug, Default)]
pub(crate) struct EarMeter {
    ears: Vec<Ear>,
}

impl EarMeter {
    /// Start afresh for a circuit.
    pub(crate) fn new(netlist: &Netlist) -> Self {
        let ears = netlist
            .elements
            .iter()
            .filter(|e| matches!(e.kind, ComponentKind::Earphone { .. }))
            .map(|e| Ear {
                component: e.component,
                nodes: (e.nodes[0], e.nodes[1]),
                filtered: (0.0, 0.0),
                time: None,
                past: VecDeque::new(),
            })
            .collect();
        Self { ears }
    }

    /// Take in one time point.
    pub(crate) fn add(&mut self, sample: &Sample) {
        for ear in &mut self.ears {
            let at = |n: NodeId| sample.voltages.get(n.0).copied();
            if let (Some(a), Some(b)) = (at(ear.nodes.0), at(ear.nodes.1)) {
                ear.add(sample.time, a - b);
            }
        }
    }

    /// What each earphone is receiving, by part.
    pub(crate) fn heard(&self) -> HashMap<ComponentId, Heard> {
        self.ears
            .iter()
            .filter_map(|e| Some((e.component, e.heard()?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::NetlistBuilder;
    use std::f64::consts::TAU;

    /// A meter fed `signal` for `seconds`, with the earphone's one result.
    fn listened(seconds: f64, signal: impl Fn(f64) -> f64) -> Option<Heard> {
        let kind = ComponentKind::Earphone { capacitance: 5e-9 };
        let netlist = NetlistBuilder::new()
            .element("EP1", kind, &["a", "0"])
            .build();
        let mut meter = EarMeter::new(&netlist);
        for n in 0..(seconds / 50e-9) as usize {
            let time = n as f64 * 50e-9;
            meter.add(&Sample {
                time,
                voltages: vec![0.0, signal(time)],
                currents: Vec::new(),
                lamps: Vec::new(),
                relays: Vec::new(),
            });
        }
        meter.heard().into_values().next()
    }

    #[test]
    fn a_tone_is_measured_through_the_carrier_left_on_it() {
        let heard = listened(15e-3, |t| {
            0.4 + 0.2 * (TAU * 500.0 * t).sin() + 0.1 * (TAU * 850e3 * t).sin()
        })
        .unwrap();
        // 0.2 V peak is 141 mV RMS.
        assert!((heard.level - 0.1414).abs() < 0.005, "{heard:?}");
        let pitch = heard.frequency.unwrap();
        assert!((pitch - 500.0).abs() < 10.0, "{pitch}");
    }

    #[test]
    fn it_is_described_in_round_figures() {
        let heard = |level, frequency| Heard { level, frequency };
        let text = describe(&heard(0.14142, Some(498.7)));
        assert_eq!(text, "500 Hz tone, 140 mV");
        assert_eq!(describe(&heard(0.0234, None)), "23 mV");
        assert_eq!(describe(&heard(1e-6, None)), "silent");
    }

    #[test]
    fn a_steady_voltage_is_silence_and_nothing_is_said_too_soon() {
        let steady = listened(15e-3, |_| 3.0).unwrap();
        assert!(steady.level < LEAST_LEVEL, "{steady:?}");
        assert_eq!(steady.frequency, None);
        assert_eq!(listened(5e-3, |_| 3.0), None);
    }
}
