//! An opto-coupler: an infrared LED and a phototransistor in one package,
//! with light the only thing between them.
//!
//! The LED is a diode and the output an NPN transistor whose base is not
//! brought out. The light is a current from the transistor's collector into
//! its base, in proportion to the current through the LED, which the
//! transistor then amplifies. The proportion is chosen to give the part's
//! current transfer ratio (output current over LED current) when the
//! transistor is not saturated. The ratio is the same at every current and
//! temperature, which a real part's is not.

use dunbrec_core::{NodeId, OPTO_BETA, opto_models};

use crate::ac::{AcContext, AcStamper};
use crate::device::{Device, StampContext, Tolerances};
use crate::semiconductor::{Bjt, BjtParams, Diode, DiodeParams};
use crate::stamp::{SolutionView, Stamper};

#[derive(Debug)]
pub(crate) struct OptoCoupler {
    name: String,
    led: Diode,
    transistor: Bjt,
    /// Photocurrent into the base for each amp through the LED.
    light: f64,
    collector: NodeId,
    base: NodeId,
}

impl OptoCoupler {
    /// `nodes` are anode, cathode, collector and emitter; `ratio` is the
    /// current transfer ratio, 1.0 for 100 %.
    pub(crate) fn new(name: String, [a, k, c, e]: [NodeId; 4], ratio: f64) -> Self {
        // The base is given its own net when internal nets are handed out.
        let base = c;
        let [led, transistor] = opto_models();
        let (led, transistor) = (
            DiodeParams::from_model(&led),
            BjtParams::from_model(&transistor),
        );
        Self {
            led: Diode::new(name.clone(), a, k, led).folded(),
            transistor: Bjt::new(name.clone(), [c, base, e], true, transistor),
            // The transistor passes its base current, and OPTO_BETA times it.
            light: ratio / (OPTO_BETA + 1.0),
            collector: c,
            base,
            name,
        }
    }

    /// The photocurrent and how it changes with the LED's voltage.
    fn photocurrent(&self, v: f64) -> (f64, f64) {
        let (i, g) = self.led.terminal(v);
        (self.light * i, self.light * g)
    }
}

impl Device for OptoCoupler {
    fn designator(&self) -> &str {
        &self.name
    }
    fn internal_nodes(&self) -> Vec<String> {
        let mut names = vec!["b".into()];
        names.extend(self.transistor.internal_nodes());
        names
    }
    fn assign_internal_nodes(&mut self, first: NodeId) {
        self.base = first;
        self.transistor.base_is(first);
        self.transistor.assign_internal_nodes(NodeId(first.0 + 1));
    }
    fn is_nonlinear(&self) -> bool {
        true
    }
    fn limited(&self) -> bool {
        self.transistor.limited()
    }
    fn reset_iteration(&self) {
        self.led.reset_iteration();
        self.transistor.reset_iteration();
    }
    fn stamp(&self, s: &mut Stamper, ctx: &StampContext) {
        self.led.stamp(s, ctx);
        self.transistor.stamp(s, ctx);
        let (a, k) = (self.led.anode, self.led.cathode);
        let v = s.iterate_voltage(a) - s.iterate_voltage(k);
        let (i, g) = self.photocurrent(v);
        // From the collector into the base.
        s.current_row(self.collector, &[(a, g), (k, -g)], i - g * v);
        s.current_row(self.base, &[(a, -g), (k, g)], g * v - i);
    }
    fn stamp_ac(&self, s: &mut AcStamper, ctx: &AcContext) {
        self.led.stamp_ac(s, ctx);
        self.transistor.stamp_ac(s, ctx);
        let (a, k) = (self.led.anode, self.led.cathode);
        let (_, g) = self.photocurrent(ctx.op.voltage(a) - ctx.op.voltage(k));
        s.current_row(self.collector, &[(a, g), (k, -g)]);
        s.current_row(self.base, &[(a, -g), (k, g)]);
    }
    /// Through each side, and never from one to the other.
    fn dc_paths(&self) -> Vec<(NodeId, NodeId)> {
        let mut paths = self.led.dc_paths();
        paths.extend(self.transistor.dc_paths());
        paths
    }
    /// The LED's current, into the anode.
    fn current(&self, sol: &SolutionView) -> f64 {
        self.led.current(sol)
    }
    fn ringing(&self) -> bool {
        self.transistor.ringing()
    }
    fn begin_transient(&mut self, sol: &SolutionView, time: f64) {
        self.transistor.begin_transient(sol, time);
    }
    fn accept_step(&mut self, sol: &SolutionView, ctx: &StampContext, restart: bool) {
        self.transistor.accept_step(sol, ctx, restart);
    }
    fn truncation_step(
        &self,
        sol: &SolutionView,
        ctx: &StampContext,
        tol: &Tolerances,
    ) -> Option<f64> {
        self.transistor.truncation_step(sol, ctx, tol)
    }
}

#[cfg(test)]
mod tests {
    use dunbrec_core::{ComponentKind as K, ModelLibrary, Netlist, NetlistBuilder, Waveform};

    use crate::circuit::Circuit;
    use crate::dc::operating_point;
    use crate::transient::{TransientOptions, transient};

    /// `led` through the opto-coupler's LED, and its output switching `load`
    /// ohms from 5 V. The output side has no ground.
    fn bench(led: Waveform, ratio: f64, load: f64) -> Netlist {
        NetlistBuilder::new()
            .element("I1", K::CurrentSource { waveform: led }, &["0", "a"])
            .element("U1", K::OptoCoupler { ratio }, &["a", "0", "c", "e"])
            .element(
                "V1",
                K::VoltageSource {
                    waveform: Waveform::Dc(5.0),
                },
                &["vcc", "e"],
            )
            .element("R1", K::Resistor { resistance: load }, &["vcc", "c"])
            .build()
    }

    /// The load's current and the transistor's voltage.
    fn output(amps: f64, ratio: f64, load: f64) -> (f64, f64) {
        let netlist = bench(Waveform::Dc(amps), ratio, load);
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let op = operating_point(&circuit).unwrap();
        let at = |n| op.voltage_by_name(n).unwrap();
        ((at("vcc") - at("c")) / load, at("c") - at("e"))
    }

    #[test]
    fn the_output_is_the_led_current_times_the_transfer_ratio() {
        for ratio in [0.5, 1.0, 2.0] {
            for amps in [1e-3, 5e-3, 15e-3] {
                let (i, _) = output(amps, ratio, 50.0);
                assert!(
                    (i / (ratio * amps) - 1.0).abs() < 0.02,
                    "{ratio} {amps}: {i}"
                );
            }
        }
    }

    #[test]
    fn it_saturates_and_it_turns_off() {
        // 10 mA through the LED can carry far more than 10 k lets through.
        let (i, volts) = output(10e-3, 1.0, 10e3);
        assert!((0.0..0.3).contains(&volts), "{volts}");
        assert!((i - 0.5e-3).abs() < 0.05e-3, "{i}");
        let (i, volts) = output(0.0, 1.0, 10e3);
        assert!(i.abs() < 1e-6 && volts > 4.9, "{i} {volts}");
    }

    /// How long the output takes to cross from one tenth to nine tenths of
    /// its swing, turning on and turning off, for a 2 mA pulse.
    fn switching(load: f64) -> (f64, f64) {
        let (start, width) = (20e-6, 300e-6);
        let pulse = Waveform::Pulse {
            v1: 0.0,
            v2: 2e-3,
            delay: start,
            rise: 1e-8,
            fall: 1e-8,
            width,
            period: 1.0,
        };
        let netlist = bench(pulse, 1.0, load);
        let circuit = Circuit::from_netlist(&netlist, &ModelLibrary::new()).unwrap();
        let options = TransientOptions::new(900e-6).with_max_step(0.2e-6);
        let res = transient(circuit, options).unwrap();
        let drop: Vec<f64> = res
            .voltage("vcc")
            .unwrap()
            .iter()
            .zip(res.voltage("c").unwrap())
            .map(|(vcc, c)| vcc - c)
            .collect();
        let most = drop.iter().copied().fold(0.0, f64::max);
        let first = |after: f64, test: &dyn Fn(f64) -> bool| {
            res.times
                .iter()
                .zip(&drop)
                .find(|&(&t, &v)| t >= after && test(v / most))
                .map(|(&t, _)| t)
                .unwrap()
        };
        let on = first(start, &|v| v > 0.9) - first(start, &|v| v > 0.1);
        let end = start + width;
        let off = first(end, &|v| v < 0.1) - first(end, &|v| v < 0.9);
        (on, off)
    }

    #[test]
    fn it_takes_microseconds_to_switch_and_longer_when_saturated() {
        let (on, off) = switching(100.0);
        assert!((1e-6..10e-6).contains(&on), "{on}");
        assert!((1e-6..10e-6).contains(&off), "{off}");
        let (_, saturated_off) = switching(10e3);
        assert!(
            (2.0 * off..300e-6).contains(&saturated_off),
            "{saturated_off} {off}"
        );
    }
}
