//! DC sweeps: the operating point solved repeatedly while sources step
//! through values. Each point starts from the previous solution, which is
//! both faster and more robust than solving every point from scratch.

use dunbrec_core::{ComponentKind, Element, ModelLibrary, Netlist, Waveform};

use crate::circuit::Circuit;
use crate::dc::OperatingPoint;
use crate::device::{StampContext, Tolerances};
use crate::error::SimError;
use crate::newton::{DC_MAX_ITERATIONS, Workspace, dc_solve, newton};

/// What a part has that a DC sweep can step through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swept {
    /// A voltage source's DC level (V).
    VoltageSource,
    /// A current source's DC level (A).
    CurrentSource,
    /// A resistor's resistance (ohms).
    Resistance,
    /// A potentiometer's wiper, from 0 (at A) to 1 (at B).
    Wiper,
}

impl Swept {
    /// The unit of the value.
    pub fn unit(self) -> &'static str {
        match self {
            Swept::VoltageSource => "V",
            Swept::CurrentSource => "A",
            Swept::Resistance => "Ω",
            Swept::Wiper => "",
        }
    }
}

/// What a DC sweep can step through on a part of this kind, if anything.
/// Capacitors and inductors do nothing at DC, so they are not here.
pub fn swept(kind: &ComponentKind) -> Option<Swept> {
    match kind {
        ComponentKind::VoltageSource { .. } => Some(Swept::VoltageSource),
        ComponentKind::CurrentSource { .. } => Some(Swept::CurrentSource),
        ComponentKind::Resistor { .. } => Some(Swept::Resistance),
        ComponentKind::Potentiometer { .. } => Some(Swept::Wiper),
        _ => None,
    }
}

pub struct DcSweeper {
    circuit: Circuit,
    elements: Vec<Element>,
    models: ModelLibrary,
    workspace: Workspace,
    /// Previous solution, the starting guess for the next point.
    x: Option<Vec<f64>>,
}

impl DcSweeper {
    /// Prepare to solve `netlist` again and again.
    ///
    /// # Errors
    ///
    /// As [`Circuit::from_netlist`].
    pub fn new(netlist: &Netlist, models: &ModelLibrary) -> Result<Self, SimError> {
        let circuit = Circuit::from_netlist(netlist, models)?;
        let workspace = Workspace::new(circuit.unknown_count());
        Ok(Self {
            circuit,
            elements: netlist.elements.clone(),
            models: models.clone(),
            workspace,
            x: None,
        })
    }

    /// Set the DC value of an independent source (by designator).
    ///
    /// # Errors
    ///
    /// If `designator` is not a voltage or current source, or the value cannot be
    /// used.
    pub fn set_source(&mut self, designator: &str, value: f64) -> Result<(), SimError> {
        match self.sweepable_kind(designator) {
            Some(Swept::VoltageSource | Swept::CurrentSource) => self.set_value(designator, value),
            _ => Err(SimError::InvalidOptions(format!(
                "'{designator}' is not a voltage or current source"
            ))),
        }
    }

    fn sweepable_kind(&self, designator: &str) -> Option<Swept> {
        self.elements
            .iter()
            .find(|e| e.designator == designator)
            .and_then(|e| swept(&e.kind))
    }

    /// Set the value that [`swept`] says a part has: a source's DC level, a
    /// resistance, or a potentiometer's wiper.
    ///
    /// # Errors
    ///
    /// If `designator` is not a part with such a value, or the value cannot
    /// be used (a resistance of zero or less, a wiper outside 0 to 1).
    pub fn set_value(&mut self, designator: &str, value: f64) -> Result<(), SimError> {
        let index = self
            .elements
            .iter()
            .position(|e| e.designator == designator && swept(&e.kind).is_some())
            .ok_or_else(|| {
                SimError::InvalidOptions(format!("'{designator}' has no value that can be swept"))
            })?;
        let element = &mut self.elements[index];
        match &mut element.kind {
            ComponentKind::VoltageSource { waveform }
            | ComponentKind::CurrentSource { waveform } => *waveform = Waveform::Dc(value),
            ComponentKind::Resistor { resistance } => {
                if value <= 0.0 || !value.is_finite() {
                    return Err(SimError::InvalidOptions(format!(
                        "'{designator}' cannot be swept to {value} ohms"
                    )));
                }
                *resistance = value;
            }
            ComponentKind::Potentiometer { wiper, .. } => {
                if !(0.0..=1.0).contains(&value) {
                    return Err(SimError::InvalidOptions(format!(
                        "'{designator}' has a wiper from 0 to 1, not {value}"
                    )));
                }
                *wiper = value;
            }
            _ => unreachable!("checked above"),
        }
        let replaced = self.circuit.replace_device(index, element, &self.models)?;
        debug_assert!(replaced, "a part keeps its structure");
        Ok(())
    }

    /// Solve the operating point for the present source values.
    ///
    /// # Errors
    ///
    /// If the circuit is singular or the solution does not converge.
    pub fn solve(&mut self) -> Result<OperatingPoint, SimError> {
        let tol = Tolerances::default();
        if !self.circuit.digital.is_empty() {
            // Logic is re-settled at every point.
            let x = crate::digital::operating_solution(&self.circuit, &mut self.workspace, &tol)?;
            return Ok(OperatingPoint::from_solution(&self.circuit, &x));
        }
        if let Some(x) = &mut self.x {
            let mut guess = x.clone();
            if newton(
                &self.circuit,
                &StampContext::DC,
                &mut guess,
                &mut self.workspace,
                DC_MAX_ITERATIONS,
                &tol,
            )
            .is_ok()
            {
                *x = guess;
                return Ok(OperatingPoint::from_solution(&self.circuit, x));
            }
        }
        let x = dc_solve(&self.circuit, false, &mut self.workspace, &tol)?;
        let op = OperatingPoint::from_solution(&self.circuit, &x);
        self.x = Some(x);
        Ok(op)
    }
}

/// `count` values from `start` to `stop` inclusive, equal ratios apart.
/// Both ends must be above zero.
pub fn log_steps(start: f64, stop: f64, count: usize) -> Vec<f64> {
    if count < 2 || start <= 0.0 || stop <= 0.0 {
        return vec![start];
    }
    let (a, b) = (start.ln(), stop.ln());
    (0..count)
        .map(|i| (a + (b - a) * i as f64 / (count - 1) as f64).exp())
        .collect()
}

/// `count` evenly spaced values from `start` to `stop` inclusive.
pub fn linear_steps(start: f64, stop: f64, count: usize) -> Vec<f64> {
    if count < 2 {
        return vec![start];
    }
    (0..count)
        .map(|i| start + (stop - start) * i as f64 / (count - 1) as f64)
        .collect()
}

/// Operating points as `source` steps through `values`.
///
/// # Errors
///
/// As [`DcSweeper::new`], [`DcSweeper::set_source`] and [`DcSweeper::solve`].
pub fn dc_sweep(
    netlist: &Netlist,
    models: &ModelLibrary,
    source: &str,
    values: &[f64],
) -> Result<Vec<OperatingPoint>, SimError> {
    let mut sweeper = DcSweeper::new(netlist, models)?;
    values
        .iter()
        .map(|&v| {
            sweeper.set_value(source, v)?;
            sweeper.solve()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::NetlistBuilder;

    fn divider() -> Netlist {
        NetlistBuilder::new()
            .element("V1", ComponentKind::VoltageSource { waveform: Waveform::Dc(10.0) }, &["in", "0"])
            .element("R1", ComponentKind::Resistor { resistance: 1e3 }, &["in", "out"])
            .element("R2", ComponentKind::Resistor { resistance: 1e3 }, &["out", "0"])
            .build()
    }

    #[test]
    fn sweeping_a_resistor_moves_the_divider() {
        let n = divider();
        let values = [1e3, 3e3, 9e3];
        let ops = dc_sweep(&n, &ModelLibrary::new(), "R1", &values).unwrap();
        for (r, op) in values.iter().zip(&ops) {
            let want = 10.0 * 1e3 / (r + 1e3);
            assert!((op.voltage_by_name("out").unwrap() - want).abs() < 1e-9, "{r}");
        }
    }

    #[test]
    fn only_parts_with_a_dc_value_can_be_swept() {
        let n = NetlistBuilder::new()
            .element("C1", ComponentKind::Capacitor { capacitance: 1e-6, initial_voltage: None }, &["a", "0"])
            .element("V1", ComponentKind::VoltageSource { waveform: Waveform::Dc(1.0) }, &["a", "0"])
            .build();
        let mut s = DcSweeper::new(&n, &ModelLibrary::new()).unwrap();
        assert!(s.set_value("C1", 2e-6).is_err());
        assert!(s.set_value("V1", 2.0).is_ok());
        assert!(s.set_source("C1", 1.0).is_err());
        assert!(s.set_value("R9", 1.0).is_err());
    }

    #[test]
    fn a_resistance_must_be_above_zero_and_log_steps_are_even_ratios() {
        let n = divider();
        let mut s = DcSweeper::new(&n, &ModelLibrary::new()).unwrap();
        assert!(s.set_value("R1", 0.0).is_err());
        assert!(s.set_value("R1", -5.0).is_err());
        let v = log_steps(10.0, 1000.0, 3);
        assert!((v[1] - 100.0).abs() < 1e-9 && (v[2] - 1000.0).abs() < 1e-9);
    }
}
