//! An antenna: the voltage its stations induce, behind the resistance and
//! capacitance of a long wire, from ground to its one pin.

use dunbrec_core::{ANTENNA_CAPACITANCE, ANTENNA_LEAK, ANTENNA_RESISTANCE, NodeId, Station};

use crate::ac::{AcContext, AcStamper, C64};
use crate::device::{Capacitor, Device, Mode, StampContext, Tolerances};
use crate::stamp::{BranchId, SolutionView, Stamper};
use crate::waveform::STEPS_PER_CARRIER;

#[derive(Debug)]
pub struct Antenna {
    name: String,
    /// Its pin.
    pin: NodeId,
    stations: Vec<Station>,
    /// The net above the source, once given; the one between the resistance
    /// and the capacitance follows it.
    emf: NodeId,
    /// The capacitance of the wire, from that second net to the pin.
    wire: Capacitor,
    branch: Option<BranchId>,
}

impl Antenna {
    pub fn new(name: String, pin: NodeId, stations: Vec<Station>) -> Self {
        let wire = Self::wire_from(&name, NodeId::GROUND, pin);
        Self {
            name,
            pin,
            stations,
            emf: NodeId::GROUND,
            wire,
            branch: None,
        }
    }

    fn wire_from(name: &str, from: NodeId, pin: NodeId) -> Capacitor {
        Capacitor::new(name.to_string(), from, pin, ANTENNA_CAPACITANCE, None)
    }

    /// The voltage all the stations induce together at time `t`.
    fn voltage(&self, t: f64) -> f64 {
        self.stations.iter().map(|s| s.value_at(t)).sum()
    }

    fn middle(&self) -> NodeId {
        NodeId(self.emf.0 + 1)
    }

    fn k(&self) -> BranchId {
        self.branch
            .unwrap_or_else(|| panic!("{}: branches not assigned", self.name))
    }
}

impl Device for Antenna {
    fn designator(&self) -> &str {
        &self.name
    }
    fn branch_count(&self) -> usize {
        1
    }
    fn assign_branches(&mut self, first: BranchId) {
        self.branch = Some(first);
    }
    fn internal_nodes(&self) -> Vec<String> {
        vec!["emf".to_string(), "wire".to_string()]
    }
    fn assign_internal_nodes(&mut self, first: NodeId) {
        self.emf = first;
        self.wire = Self::wire_from(&self.name, self.middle(), self.pin);
    }
    fn stamp(&self, s: &mut Stamper, ctx: &StampContext) {
        let v = match ctx.mode {
            Mode::Dc { .. } => 0.0,
            Mode::Transient { .. } => self.voltage(ctx.time),
        };
        s.voltage_source(self.emf, NodeId::GROUND, self.k(), v * ctx.source_scale);
        s.conductance(self.emf, self.middle(), 1.0 / ANTENNA_RESISTANCE);
        s.conductance(self.pin, NodeId::GROUND, 1.0 / ANTENNA_LEAK);
        self.wire.stamp(s, ctx);
    }
    fn stamp_ac(&self, s: &mut AcStamper, ctx: &AcContext) {
        let v = if ctx.excited { 1.0 } else { 0.0 };
        s.voltage_source(self.emf, NodeId::GROUND, self.k(), C64::new(v, 0.0));
        s.conductance(self.emf, self.middle(), 1.0 / ANTENNA_RESISTANCE);
        s.conductance(self.pin, NodeId::GROUND, 1.0 / ANTENNA_LEAK);
        self.wire.stamp_ac(s, ctx);
    }
    fn dc_paths(&self) -> Vec<(NodeId, NodeId)> {
        vec![
            (self.emf, NodeId::GROUND),
            (self.emf, self.middle()),
            (self.pin, NodeId::GROUND),
        ]
    }
    fn voltage_constraints(&self) -> Vec<(NodeId, NodeId)> {
        vec![(self.emf, NodeId::GROUND)]
    }
    /// The current into the antenna at its pin: what leaks to ground, less
    /// what the wire sends out.
    fn current(&self, sol: &SolutionView) -> f64 {
        sol.voltage(self.pin) / ANTENNA_LEAK - self.wire.current(sol)
    }
    fn begin_transient(&mut self, sol: &SolutionView, time: f64) {
        self.wire.begin_transient(sol, time);
    }
    fn accept_step(&mut self, sol: &SolutionView, ctx: &StampContext, restart: bool) {
        self.wire.accept_step(sol, ctx, restart);
    }
    fn truncation_step(
        &self,
        sol: &SolutionView,
        ctx: &StampContext,
        tol: &Tolerances,
    ) -> Option<f64> {
        self.wire.truncation_step(sol, ctx, tol)
    }
    fn ringing(&self) -> bool {
        self.wire.ringing()
    }
    fn max_step(&self) -> Option<f64> {
        let highest = self.stations.iter().map(|s| s.frequency).reduce(f64::max)?;
        Some(1.0 / (highest * STEPS_PER_CARRIER))
    }
}
