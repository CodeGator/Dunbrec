//! DC sweeps: the operating point solved repeatedly while sources step
//! through values. Each point starts from the previous solution, which is
//! both faster and more robust than solving every point from scratch.

use dunbrec_core::{ComponentKind, ModelLibrary, Netlist, Waveform};

use crate::circuit::Circuit;
use crate::dc::OperatingPoint;
use crate::device::{StampContext, Tolerances};
use crate::error::SimError;
use crate::newton::{DC_MAX_ITERATIONS, Workspace, dc_solve, newton};
use crate::semiconductor::NOMINAL_CELSIUS;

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
    /// The temperature of the whole circuit (°C), not a part's value; see
    /// [`temperature_sweep`].
    Temperature,
}

impl Swept {
    /// The unit of the value.
    pub fn unit(self) -> &'static str {
        match self {
            Swept::VoltageSource => "V",
            Swept::CurrentSource => "A",
            Swept::Resistance => "Ω",
            Swept::Wiper => "",
            Swept::Temperature => "°C",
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
    /// The circuit as it is now, with the values swept so far.
    netlist: Netlist,
    /// The temperature it is solved at (°C).
    celsius: f64,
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
        let celsius = netlist.temperature.unwrap_or(NOMINAL_CELSIUS);
        let workspace = Workspace::new(circuit.unknown_count());
        Ok(Self {
            circuit,
            netlist: netlist.clone(),
            celsius,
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
        self.netlist
            .elements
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
            .netlist
            .elements
            .iter()
            .position(|e| e.designator == designator && swept(&e.kind).is_some())
            .ok_or_else(|| {
                SimError::InvalidOptions(format!("'{designator}' has no value that can be swept"))
            })?;
        let element = &mut self.netlist.elements[index];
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

    /// Solve from now on at `celsius` degrees, with every diode, transistor
    /// and LED behaving as it does at that temperature.
    ///
    /// # Errors
    ///
    /// If `celsius` is not above absolute zero, or the circuit cannot be
    /// built again.
    pub fn set_temperature(&mut self, celsius: f64) -> Result<(), SimError> {
        self.circuit = Circuit::from_netlist_at(&self.netlist, &self.models, celsius)?;
        self.celsius = celsius;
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

/// Operating points as the temperature steps through `celsius`.
///
/// # Errors
///
/// As [`DcSweeper::new`], [`DcSweeper::set_temperature`] and [`DcSweeper::solve`].
pub fn temperature_sweep(
    netlist: &Netlist,
    models: &ModelLibrary,
    celsius: &[f64],
) -> Result<Vec<OperatingPoint>, SimError> {
    let mut sweeper = DcSweeper::new(netlist, models)?;
    celsius
        .iter()
        .map(|&t| {
            sweeper.set_temperature(t)?;
            sweeper.solve()
        })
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
            .element(
                "V1",
                ComponentKind::VoltageSource {
                    waveform: Waveform::Dc(10.0),
                },
                &["in", "0"],
            )
            .element(
                "R1",
                ComponentKind::Resistor { resistance: 1e3 },
                &["in", "out"],
            )
            .element(
                "R2",
                ComponentKind::Resistor { resistance: 1e3 },
                &["out", "0"],
            )
            .build()
    }

    #[test]
    fn sweeping_a_resistor_moves_the_divider() {
        let n = divider();
        let values = [1e3, 3e3, 9e3];
        let ops = dc_sweep(&n, &ModelLibrary::new(), "R1", &values).unwrap();
        for (r, op) in values.iter().zip(&ops) {
            let want = 10.0 * 1e3 / (r + 1e3);
            assert!(
                (op.voltage_by_name("out").unwrap() - want).abs() < 1e-9,
                "{r}"
            );
        }
    }

    #[test]
    fn only_parts_with_a_dc_value_can_be_swept() {
        let n = NetlistBuilder::new()
            .element(
                "C1",
                ComponentKind::Capacitor {
                    capacitance: 1e-6,
                    initial_voltage: None,
                },
                &["a", "0"],
            )
            .element(
                "V1",
                ComponentKind::VoltageSource {
                    waveform: Waveform::Dc(1.0),
                },
                &["a", "0"],
            )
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

    fn diode_circuit() -> Netlist {
        NetlistBuilder::new()
            .element(
                "V1",
                ComponentKind::VoltageSource {
                    waveform: Waveform::Dc(5.0),
                },
                &["in", "0"],
            )
            .element(
                "R1",
                ComponentKind::Resistor { resistance: 1e3 },
                &["in", "a"],
            )
            .element(
                "D1",
                ComponentKind::Diode { model: "D".into() },
                &["a", "0"],
            )
            .build()
    }

    fn models() -> ModelLibrary {
        let mut m = ModelLibrary::new();
        m.insert(dunbrec_core::DeviceModel::new(
            "D",
            dunbrec_core::ModelKind::Diode,
        ));
        m
    }

    #[test]
    fn a_diode_drops_about_two_millivolts_less_for_each_degree() {
        let n = diode_circuit();
        let ops = temperature_sweep(&n, &models(), &[-25.0, 27.0, 77.0, 127.0]).unwrap();
        let v: Vec<f64> = ops
            .iter()
            .map(|op| op.voltage_by_name("a").unwrap())
            .collect();
        assert!(v.windows(2).all(|w| w[1] < w[0]), "{v:?}");
        let slope = (v[3] - v[0]) / 152.0;
        assert!((-3.0e-3..-1.5e-3).contains(&slope), "{slope}");
    }

    #[test]
    fn the_nominal_temperature_changes_nothing() {
        let n = diode_circuit();
        let plain = dc_sweep(&n, &models(), "V1", &[5.0]).unwrap();
        let hot = temperature_sweep(&n, &models(), &[NOMINAL_CELSIUS]).unwrap();
        assert_eq!(plain[0].voltage_by_name("a"), hot[0].voltage_by_name("a"));
        assert!(temperature_sweep(&n, &models(), &[-300.0]).is_err());
    }

    #[test]
    fn a_circuit_remembers_its_temperature_and_a_sweep_starts_from_it() {
        let mut n = diode_circuit();
        let at = |n: &Netlist| {
            crate::operating_point(&Circuit::from_netlist(n, &models()).unwrap())
                .unwrap()
                .voltage_by_name("a")
                .unwrap()
        };
        let cool = at(&n);
        n.temperature = Some(100.0);
        let hot = at(&n);
        assert!(hot < cool - 0.1, "{cool} {hot}");
        // The sweep's first point, before it is told another, is the same.
        let mut s = DcSweeper::new(&n, &models()).unwrap();
        assert_eq!(s.solve().unwrap().voltage_by_name("a"), Some(hot));
    }
}
