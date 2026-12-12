//! The power reaching each loudspeaker of a running circuit, which the canvas
//! shows beside it.

use std::collections::HashMap;

use dunbrec_core::{ComponentId, ComponentKind, Netlist};
use dunbrec_sim::Sample;

use crate::leds::Trace;

/// The stretch of simulated time the power is averaged over (s): a cycle of
/// 20 Hz, the lowest note heard.
const WINDOW: f64 = 0.050;

/// Less than this is shown as nothing (W).
pub(crate) const LEAST_POWER: f64 = 1e-6;

/// How many sound waves are drawn beside a speaker receiving `power` watts:
/// none to three.
pub(crate) fn waves(power: f64) -> usize {
    [1e-3, 20e-3, 200e-3]
        .iter()
        .filter(|&&threshold| power >= threshold)
        .count()
}

/// One speaker being followed.
#[derive(Debug)]
struct Cone {
    /// Its netlist element and component.
    element: usize,
    component: ComponentId,
    impedance: f64,
    /// The power in its coil's resistance.
    trace: Trace,
}

#[derive(Debug, Default)]
pub(crate) struct SpeakerMeter {
    cones: Vec<Cone>,
}

impl SpeakerMeter {
    /// Start afresh for a circuit.
    pub(crate) fn new(netlist: &Netlist) -> Self {
        let cones = netlist
            .elements
            .iter()
            .enumerate()
            .filter_map(|(element, e)| {
                // A buzzer sounds like a speaker, and is a resistor.
                let impedance = match e.kind {
                    ComponentKind::Speaker { impedance } => impedance,
                    ComponentKind::Buzzer { .. } => e.kind.load_resistance()?,
                    _ => return None,
                };
                Some(Cone {
                    element,
                    component: e.component,
                    impedance,
                    trace: Trace::default(),
                })
            })
            .collect();
        Self { cones }
    }

    /// Take in one time point.
    pub(crate) fn add(&mut self, sample: &Sample) {
        for cone in &mut self.cones {
            if let Some(current) = sample.currents.get(cone.element) {
                let power = current * current * cone.impedance;
                cone.trace.add(sample.time, power, WINDOW);
            }
        }
    }

    /// The power (W) reaching each speaker, by part, averaged.
    pub(crate) fn powers(&self) -> HashMap<ComponentId, f64> {
        self.cones
            .iter()
            .filter(|c| !c.trace.is_empty())
            .map(|c| (c.component, c.trace.average()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::NetlistBuilder;

    #[test]
    fn the_power_of_a_tone_is_averaged() {
        let netlist = NetlistBuilder::new()
            .element(
                "LS1",
                ComponentKind::Speaker { impedance: 8.0 },
                &["a", "0"],
            )
            .build();
        let id = netlist.elements[0].component;
        let mut meter = SpeakerMeter::new(&netlist);
        assert!(meter.powers().is_empty());
        // 0.5 A peak at 1 kHz into 8 ohms: 1 W on average.
        for n in 0..20_000 {
            let time = f64::from(n) * 10e-6;
            meter.add(&Sample {
                time,
                voltages: Vec::new(),
                currents: vec![0.5 * (std::f64::consts::TAU * 1e3 * time).sin()],
                lamps: Vec::new(),
                relays: Vec::new(),
            });
        }
        let power = meter.powers()[&id];
        assert!((power - 1.0).abs() < 0.01, "{power}");
    }

    #[test]
    fn louder_shows_more_waves() {
        assert_eq!(waves(0.0), 0);
        assert_eq!(waves(5e-3), 1);
        assert_eq!(waves(0.05), 2);
        assert_eq!(waves(0.5), 3);
    }
}
