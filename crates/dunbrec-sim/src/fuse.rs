//! A fuse: a small resistance until it has carried too much for too long,
//! and then an open circuit for good.

use dunbrec_core::{FUSE_R_BLOWN, FuseHeat, NodeId};

use crate::ac::{AcContext, AcStamper};
use crate::device::{Device, Mode, StampContext};
use crate::stamp::{SolutionView, Stamper};

#[derive(Debug)]
pub(crate) struct Fuse {
    pub name: String,
    pub p: NodeId,
    pub n: NodeId,
    /// What it will carry (A).
    pub rating: f64,
    /// Its resistance while whole (Ω).
    pub r_on: f64,
    pub heat: FuseHeat,
}

impl Fuse {
    fn resistance(&self) -> f64 {
        if self.heat.blown() {
            FUSE_R_BLOWN
        } else {
            self.r_on
        }
    }
}

impl Device for Fuse {
    fn designator(&self) -> &str {
        &self.name
    }
    fn stores_energy(&self) -> bool {
        // What it did before decides what it does: it may have blown.
        true
    }
    fn stamp(&self, s: &mut Stamper, _ctx: &StampContext) {
        s.conductance(self.p, self.n, 1.0 / self.resistance());
    }
    fn stamp_ac(&self, s: &mut AcStamper, _ctx: &AcContext) {
        s.conductance(self.p, self.n, 1.0 / self.resistance());
    }
    fn dc_paths(&self) -> Vec<(NodeId, NodeId)> {
        vec![(self.p, self.n)]
    }
    fn current(&self, sol: &SolutionView) -> f64 {
        (sol.voltage(self.p) - sol.voltage(self.n)) / self.resistance()
    }
    fn accept_step(&mut self, sol: &SolutionView, ctx: &StampContext, _restart: bool) {
        if let Mode::Transient { h, .. } = ctx.mode {
            let amps = self.current(sol);
            self.heat.add(amps, self.rating, h);
        }
    }
}
