//! An electret microphone: a capsule with a transistor inside, which draws a
//! small steady current from whatever powers it, more and less with the sound.
//! The sound here is a sine wave.
//!
//! With `v` across it, it draws `(bias + signal(t)) · tanh(v / knee)`: all of
//! it from about a volt, less as it is starved, and none unpowered.

use dunbrec_core::{MICROPHONE_CURRENT, NodeId};
use num_complex::Complex64 as C64;

use crate::ac::{AcContext, AcStamper};
use crate::device::{Device, StampContext};
use crate::stamp::{SolutionView, Stamper};

/// The voltage by which the current is mostly there (V).
const KNEE: f64 = 0.4;

#[derive(Debug)]
pub struct Microphone {
    pub name: String,
    pub plus: NodeId,
    pub minus: NodeId,
    /// Peak of the signal current (A) and its frequency (Hz).
    pub amplitude: f64,
    pub frequency: f64,
    /// Time of the latest solution, so `current` reports the right value.
    pub time: f64,
}

impl Microphone {
    /// What it would draw at `time` with plenty of voltage.
    fn full(&self, time: f64) -> f64 {
        let phase = std::f64::consts::TAU * self.frequency * time;
        MICROPHONE_CURRENT + self.amplitude * phase.sin()
    }

    /// The current at `time` with `v` across it, and how it changes with `v`.
    fn drawn(&self, time: f64, v: f64) -> (f64, f64) {
        let full = self.full(time);
        let share = (v / KNEE).tanh();
        (full * share, full * (1.0 - share * share) / KNEE)
    }
}

impl Device for Microphone {
    fn designator(&self) -> &str {
        &self.name
    }

    fn is_nonlinear(&self) -> bool {
        true
    }

    fn stamp(&self, s: &mut Stamper, ctx: &StampContext) {
        let v = s.iterate_voltage(self.plus) - s.iterate_voltage(self.minus);
        let (i, g) = self.drawn(ctx.time, v);
        let scale = ctx.source_scale;
        s.conductance(self.plus, self.minus, g * scale);
        s.current(self.plus, self.minus, (i - g * v) * scale);
    }

    /// Its own sound is not an AC source; to the circuit it is a high
    /// resistance.
    fn stamp_ac(&self, s: &mut AcStamper, ctx: &AcContext) {
        let v = ctx.op.voltage(self.plus) - ctx.op.voltage(self.minus);
        let (_, g) = self.drawn(0.0, v);
        s.admittance(self.plus, self.minus, C64::new(g, 0.0));
    }

    fn dc_paths(&self) -> Vec<(NodeId, NodeId)> {
        vec![(self.plus, self.minus)]
    }

    fn current(&self, sol: &SolutionView) -> f64 {
        let v = sol.voltage(self.plus) - sol.voltage(self.minus);
        self.drawn(self.time, v).0
    }

    fn begin_transient(&mut self, _sol: &SolutionView, time: f64) {
        self.time = time;
    }

    fn accept_step(&mut self, _sol: &SolutionView, ctx: &StampContext, _restart: bool) {
        self.time = ctx.time;
    }

    /// Short enough to draw the sine.
    fn max_step(&self) -> Option<f64> {
        (self.amplitude > 0.0).then(|| 0.02 / self.frequency)
    }
}

#[cfg(test)]
mod tests {
    use dunbrec_core::{ComponentKind as K, ModelLibrary, Netlist, NetlistBuilder, Waveform};

    use crate::{Circuit, TransientOptions, operating_point, transient};

    /// A microphone powered from `volts` through `ohms`, on net `mic`, its
    /// signal taken through a capacitor to net `out`.
    fn powered(volts: f64, ohms: f64, amplitude: f64) -> Netlist {
        let supply = K::VoltageSource {
            waveform: Waveform::Dc(volts),
        };
        let microphone = K::Microphone {
            amplitude,
            frequency: 1e3,
        };
        let capacitor = K::Capacitor {
            capacitance: 1e-6,
            initial_voltage: None,
        };
        NetlistBuilder::new()
            .element("V1", supply, &["vcc", "0"])
            .element("R1", K::Resistor { resistance: ohms }, &["vcc", "mic"])
            .element("MK1", microphone, &["mic", "0"])
            .element("C1", capacitor, &["mic", "out"])
            .element("R2", K::Resistor { resistance: 1e6 }, &["out", "0"])
            .build()
    }

    fn at_rest(netlist: &Netlist) -> (f64, f64) {
        let circuit = Circuit::from_netlist(netlist, &ModelLibrary::new()).unwrap();
        assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
        let op = operating_point(&circuit).unwrap();
        (
            op.voltage_by_name("mic").unwrap(),
            op.current("MK1").unwrap(),
        )
    }

    #[test]
    fn it_draws_its_current_through_the_resistor() {
        // 5 V less 0.4 mA through 2.2 kΩ.
        let (volts, amps) = at_rest(&powered(5.0, 2.2e3, 10e-6));
        assert!((volts - 4.12).abs() < 0.01, "{volts}");
        assert!((amps - 0.4e-3).abs() < 1e-6, "{amps}");
        // Starved by too large a resistor, it holds a fraction of a volt.
        for ohms in [22e3, 1e6] {
            let (volts, amps) = at_rest(&powered(5.0, ohms, 10e-6));
            assert!(volts > 0.0 && volts < 0.5, "{ohms}: {volts}");
            assert!((amps - (5.0 - volts) / ohms).abs() < 1e-8, "{amps}");
        }
        // Unpowered it does nothing.
        let (volts, amps) = at_rest(&powered(0.0, 2.2e3, 10e-6));
        assert!(volts.abs() < 1e-9 && amps.abs() < 1e-12, "{volts} {amps}");
    }

    #[test]
    fn its_sound_is_a_sine_wave_across_the_resistor() {
        let netlist = powered(5.0, 2.2e3, 10e-6);
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let result = transient(circuit, TransientOptions::new(10e-3)).unwrap();
        let out = result.voltage("out").unwrap();
        let from = result.times.iter().position(|&t| t > 5e-3).unwrap();
        let (low, high) = out[from..]
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)));
        // 10 µA × 2.2 kΩ = 22 mV each way.
        assert!((high - 0.022).abs() < 0.001, "{high}");
        assert!((low + 0.022).abs() < 0.001, "{low}");
        // 1 kHz: up through zero five times in 5 ms.
        let rises = out[from..]
            .windows(2)
            .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
            .count();
        assert!((4..=6).contains(&rises), "{rises}");
    }

    #[test]
    fn a_signal_it_could_not_make_is_refused() {
        for (amplitude, frequency) in [(-1e-6, 1e3), (1e-3, 1e3), (1e-6, 0.0)] {
            let microphone = K::Microphone {
                amplitude,
                frequency,
            };
            let netlist = NetlistBuilder::new()
                .element("MK1", microphone, &["a", "0"])
                .build();
            let built = Circuit::from_netlist(&netlist, &ModelLibrary::new());
            assert!(built.is_err(), "{amplitude} {frequency}");
        }
    }
}
