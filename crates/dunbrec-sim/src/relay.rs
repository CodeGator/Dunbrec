//! A relay's coil. Its contacts are [`SwitchDriver`](crate::digital::SwitchDriver)s,
//! moved by the digital engine, which watches the coil's current as the voltage
//! across the resistance of its wire (the circuit builder wires them up).

use dunbrec_core::{NodeId, RELAY_COIL_LOSS_RATIO, relay_coil_resistances};

use crate::ac::{AcContext, AcStamper};
use crate::device::{CoupledWindings, Device, StampContext, Tolerances};
use crate::stamp::{BranchId, SolutionView, Stamper};

/// Name of the internal net between the coil's resistance and its inductance.
pub(crate) const COIL_NET: &str = "coil";

/// From pin `p` to pin `n`: the resistance of the wire and the inductance in
/// series, with the losses across the two ([`relay_coil_resistances`]). The
/// voltage on the wire's resistance follows the inductance's current, which
/// cannot jump, so the contacts' thresholds are always crossed smoothly; at a
/// steady current it is the voltage applied.
#[derive(Debug)]
pub struct RelayCoil {
    name: String,
    p: NodeId,
    n: NodeId,
    resistance: f64,
    inductance: f64,
    /// The internal net, once given.
    middle: NodeId,
    /// The inductance, solved with the care a transformer's winding needs:
    /// a diode across it would otherwise be lost beside it.
    winding: CoupledWindings,
    branch: Option<BranchId>,
}

impl RelayCoil {
    pub fn new(name: String, p: NodeId, n: NodeId, resistance: f64, inductance: f64) -> Self {
        let winding = Self::winding_from(&name, NodeId::GROUND, n, inductance);
        Self {
            name,
            p,
            n,
            resistance,
            inductance,
            middle: NodeId::GROUND,
            winding,
            branch: None,
        }
    }

    fn winding_from(name: &str, from: NodeId, to: NodeId, inductance: f64) -> CoupledWindings {
        CoupledWindings::new(name.to_string(), &[(from, to, inductance, 0.0)], 1.0)
    }

    /// The conductance of the wire, and that of the losses.
    fn conductances(&self) -> (f64, f64) {
        let (wire, loss) = relay_coil_resistances(self.resistance);
        (1.0 / wire, 1.0 / loss)
    }
}

impl Device for RelayCoil {
    fn designator(&self) -> &str {
        &self.name
    }
    fn branch_count(&self) -> usize {
        1
    }
    fn assign_branches(&mut self, first: BranchId) {
        self.branch = Some(first);
        self.winding.assign_branches(first);
    }
    fn internal_nodes(&self) -> Vec<String> {
        vec![COIL_NET.to_string()]
    }
    fn assign_internal_nodes(&mut self, first: NodeId) {
        self.middle = first;
        self.winding = Self::winding_from(&self.name, first, self.n, self.inductance);
        if let Some(branch) = self.branch {
            self.winding.assign_branches(branch);
        }
    }
    fn stamp(&self, s: &mut Stamper, ctx: &StampContext) {
        let (wire, loss) = self.conductances();
        s.conductance(self.p, self.middle, wire);
        s.conductance(self.p, self.n, loss);
        self.winding.stamp(s, ctx);
    }
    fn stamp_ac(&self, s: &mut AcStamper, ctx: &AcContext) {
        let (wire, loss) = self.conductances();
        s.conductance(self.p, self.middle, wire);
        s.conductance(self.p, self.n, loss);
        self.winding.stamp_ac(s, ctx);
    }
    fn dc_paths(&self) -> Vec<(NodeId, NodeId)> {
        vec![(self.p, self.middle), (self.middle, self.n)]
    }
    fn voltage_constraints(&self) -> Vec<(NodeId, NodeId)> {
        vec![(self.middle, self.n)]
    }
    /// The current into the coil at its first pin: the wire's and the
    /// losses'.
    fn current(&self, sol: &SolutionView) -> f64 {
        let (wire, loss) = self.conductances();
        let p = sol.voltage(self.p);
        wire * (p - sol.voltage(self.middle)) + loss * (p - sol.voltage(self.n))
    }
    fn begin_transient(&mut self, sol: &SolutionView, time: f64) {
        self.winding.begin_transient(sol, time);
    }
    fn accept_step(&mut self, sol: &SolutionView, ctx: &StampContext, restart: bool) {
        self.winding.accept_step(sol, ctx, restart);
    }
    fn truncation_step(
        &self,
        sol: &SolutionView,
        ctx: &StampContext,
        tol: &Tolerances,
    ) -> Option<f64> {
        self.winding.truncation_step(sol, ctx, tol)
    }
    /// A fifth of the time the spike lasts when the coil's current is cut
    /// off: it must be seen at its height.
    fn first_step(&self) -> Option<f64> {
        let around = self.resistance * (RELAY_COIL_LOSS_RATIO + 1.0);
        Some(self.inductance / around / 5.0)
    }
    fn ringing(&self) -> bool {
        self.winding.ringing()
    }
}
