//! Builds the simulator's view of a circuit from a [`Netlist`].

use std::collections::{BTreeSet, HashSet};

use dunbrec_core::{
    ComponentKind, ConnectorForm, Element, MAX_FREQUENCY, MAX_STATIONS, MICROPHONE_CURRENT,
    ModelLibrary, Netlist, NodeId, Plug, Polarity, RELAY_R_OFF, RELAY_R_ON, Severity, Station,
    SwitchForm, Waveform,
};

use crate::device::StampContext;
use crate::device::{
    Capacitor, Cccs, Ccvs, ControlledPins, CoupledWindings, CurrentSource, Device, Inductor,
    Potentiometer, Resistor, SwitchContacts, Vccs, Vcvs, VoltageSource,
};
use crate::digital::{
    CMOS_5V, DigitalDriver, HC14_FALL, HC14_RISE, InputSense, LogicFamily, NullDevice, PartSpec,
    SegmentDriver, SwitchDriver,
};
use crate::error::{SimError, SimWarning};
use crate::linalg::{DenseMatrix, LinearSolver};
use crate::macromodel::{
    CD4066_EDGE, CD4066_R_OFF, Composite, LM393_EDGE, LM393_PORTS, LM393_R_ON, TIMER555_EDGE,
    TIMER555_PORTS, TIMER555_R_OFF, TIMER555_R_ON, TLC555_EDGE, TLC555_R_ON, cd4066, dc_motor,
    dip_switch, earphone, hc4051, led_display, lm317, lm386, lm393, lm7805, opamp, speaker,
    timer555, tlc555,
};
use crate::mcu::{McuPin, McuSpec};
use crate::microphone::Microphone;
use crate::opto::OptoCoupler;
use crate::radio::Antenna;
use crate::relay::{COIL_NET, RelayCoil};
use crate::semiconductor::{
    AtTemperature, Bjt, BjtParams, Diode, DiodeParams, Jfet, JfetParams, Mosfet, MosfetParams,
    NOMINAL_CELSIUS,
};
use crate::stamp::{BranchId, Stamper, node_rows};

/// Conductance used to tie DC-floating nodes to ground (1 TΩ).
pub const FLOATING_SHUNT: f64 = 1e-12;

#[derive(Debug)]
pub struct Circuit {
    pub(crate) devices: Vec<Box<dyn Device>>,
    pub(crate) node_names: Vec<String>,
    /// Designator owning each branch, for error messages.
    pub(crate) branch_owners: Vec<String>,
    /// Nodes given a [`FLOATING_SHUNT`] to ground.
    pub(crate) shunted: Vec<NodeId>,
    /// Per device: first branch and first internal node it was given, so
    /// a replacement device can take over the same unknowns.
    slots: Vec<(Option<BranchId>, Option<NodeId>)>,
    /// What each display is, by device index, to name its LEDs.
    pub(crate) displays: std::collections::HashMap<usize, ComponentKind>,
    /// Digital parts and how they are wired (their drivers follow the
    /// netlist elements in `devices`).
    pub(crate) digital: Vec<PartSpec>,
    /// Microcontrollers and how they are wired (their pin devices follow
    /// the netlist elements in `devices`).
    pub(crate) mcus: Vec<McuSpec>,
    /// Firmware source files of the schematic (for `source:` firmware).
    pub(crate) sources: std::collections::BTreeMap<String, dunbrec_core::SourceFile>,
    pub(crate) warnings: Vec<SimWarning>,
    /// The temperature the semiconductors were built for (°C).
    temperature: f64,
}

impl Circuit {
    /// Prepare a netlist for simulation. Fails if the netlist has errors,
    /// uses unsupported devices, has invalid values, or is topologically
    /// unsolvable (voltage-source loops, current sources with no return path).
    ///
    /// # Errors
    ///
    /// As above.
    pub fn from_netlist(netlist: &Netlist, models: &ModelLibrary) -> Result<Self, SimError> {
        Self::from_netlist_at(
            netlist,
            models,
            netlist.temperature.unwrap_or(NOMINAL_CELSIUS),
        )
    }

    /// As [`Circuit::from_netlist`], with the diodes, transistors and LEDs
    /// behaving as they do at `celsius` degrees. Models are given for 27 °C;
    /// resistors, capacitors and the other parts do not change with it.
    ///
    /// # Errors
    ///
    /// As [`Circuit::from_netlist`], and if the temperature is not above
    /// absolute zero.
    pub fn from_netlist_at(
        netlist: &Netlist,
        models: &ModelLibrary,
        celsius: f64,
    ) -> Result<Self, SimError> {
        if !celsius.is_finite() || celsius <= -273.15 {
            return Err(SimError::InvalidOptions(format!(
                "{celsius} °C is not a temperature"
            )));
        }
        let _built_at = AtTemperature::new(celsius);
        let errors: Vec<_> = netlist
            .diagnostics
            .iter()
            .filter(|d| d.severity() == Severity::Error)
            .cloned()
            .collect();
        if !errors.is_empty() {
            return Err(SimError::Netlist(errors));
        }

        let mut devices = Vec::with_capacity(netlist.elements.len());
        let mut slots = Vec::with_capacity(netlist.elements.len());
        let mut branch_owners = Vec::new();
        let mut node_names: Vec<String> = netlist.nodes.iter().map(|n| n.name.clone()).collect();
        for element in &netlist.elements {
            // A netlist can be put together by hand: what the devices take
            // for granted is checked first.
            let places = !matches!(
                element.kind,
                ComponentKind::Ground | ComponentKind::Junction
            );
            if !places
                || element.nodes.len() != element.kind.pins().len()
                || element.nodes.iter().any(|n| n.0 >= netlist.nodes.len())
            {
                return Err(invalid(element, "its connections do not fit the part"));
            }
            let mut device = make_device(element, models)?;
            let count = device.branch_count();
            let mut slot = (None, None);
            if count > 0 {
                slot.0 = Some(BranchId(branch_owners.len()));
                device.assign_branches(BranchId(branch_owners.len()));
                branch_owners.extend(std::iter::repeat_n(element.designator.clone(), count));
            }
            // Internal nodes are named "<designator>#<suffix>", e.g. "Q1#b".
            let internal = device.internal_nodes();
            if !internal.is_empty() {
                slot.1 = Some(NodeId(node_names.len()));
                device.assign_internal_nodes(NodeId(node_names.len()));
                node_names.extend(
                    internal
                        .iter()
                        .map(|suffix| format!("{}#{suffix}", element.designator)),
                );
            }
            devices.push(device);
            slots.push(slot);
        }

        // Digital parts: one analog driver per output, after the elements
        // so device indices still match netlist element indices.
        let mut digital = Vec::new();
        let mut mcus = Vec::new();
        for (index, element) in netlist.elements.iter().enumerate() {
            if let ComponentKind::Relay { .. } = element.kind {
                let (spec, switches) = relay_logic(
                    index,
                    element,
                    devices[index].as_ref(),
                    slots[index],
                    devices.len(),
                )?;
                for switch in switches {
                    devices.push(Box::new(switch));
                    slots.push((None, None));
                }
                digital.push(spec);
                continue;
            }
            if let ComponentKind::Lm393 = element.kind {
                let (spec, switch) = lm393_logic(index, element, devices.len());
                devices.push(Box::new(switch));
                slots.push((None, None));
                digital.push(spec);
                continue;
            }
            if matches!(
                element.kind,
                ComponentKind::Timer555 | ComponentKind::Tlc555
            ) {
                let (spec, switches) = timer555_logic(
                    index,
                    element,
                    devices[index].as_ref(),
                    slots[index],
                    devices.len(),
                );
                for switch in switches {
                    devices.push(Box::new(switch));
                    slots.push((None, None));
                }
                digital.push(spec);
                continue;
            }
            if let ComponentKind::Cd4066 { r_on } = element.kind {
                let (spec, switches) = cd4066_logic(
                    index,
                    element,
                    r_on,
                    devices[index].as_ref(),
                    slots[index],
                    devices.len(),
                )?;
                for switch in switches {
                    devices.push(Box::new(switch));
                    slots.push((None, None));
                }
                digital.push(spec);
                continue;
            }
            if let ComponentKind::Hc4051 { r_on } = element.kind {
                let (spec, switches) = hc4051_logic(
                    index,
                    element,
                    r_on,
                    devices[index].as_ref(),
                    slots[index],
                    devices.len(),
                );
                for switch in switches {
                    devices.push(Box::new(switch));
                    slots.push((None, None));
                }
                digital.push(spec);
                continue;
            }
            if let ComponentKind::Max7219 { segment_current } = element.kind {
                let mut inputs = Vec::new();
                let mut drivers = Vec::new();
                let mut output_nodes = Vec::new();
                for (pin, &node) in element.kind.pins().iter().zip(&element.nodes) {
                    if pin.domain == dunbrec_core::PinDomain::DigitalIn {
                        inputs.push(InputSense::logic(node, &CMOS_5V));
                        continue;
                    }
                    let name = format!("{}:{}", element.designator, pin.name);
                    drivers.push(devices.len());
                    // DOUT is logic; a digit sinks the current of all its
                    // segments; a segment gives a steady current.
                    if pin.name == "DOUT" {
                        output_nodes.push(Some(node));
                        devices.push(Box::new(DigitalDriver::new(name, node, CMOS_5V)));
                    } else if pin.name.starts_with("DIG") {
                        output_nodes.push(None);
                        let family = LogicFamily {
                            r_out: MAX7219_DIGIT_R,
                            ..CMOS_5V
                        };
                        devices.push(Box::new(DigitalDriver::new(name, node, family)));
                    } else {
                        output_nodes.push(None);
                        devices.push(Box::new(SegmentDriver::new(name, node, segment_current)));
                    }
                    slots.push((None, None));
                }
                digital.push(PartSpec {
                    element: index,
                    kind: element.kind.clone(),
                    inputs,
                    drivers,
                    output_nodes,
                });
                continue;
            }
            if !element.kind.is_digital() {
                continue;
            }
            if matches!(element.kind, ComponentKind::Mcu { .. }) {
                let mut drivers = Vec::new();
                for (pin, &node) in element.kind.pins().iter().zip(&element.nodes) {
                    drivers.push(devices.len());
                    devices.push(Box::new(McuPin::new(
                        format!("{}:{}", element.designator, pin.name),
                        node,
                    )));
                    slots.push((None, None));
                }
                mcus.push(McuSpec {
                    element: index,
                    designator: element.designator.clone(),
                    kind: element.kind.clone(),
                    nodes: element.nodes.clone(),
                    drivers,
                });
                continue;
            }
            let mut inputs = Vec::new();
            let mut drivers = Vec::new();
            let mut output_nodes = Vec::new();
            for (pin, &node) in element.kind.pins().iter().zip(&element.nodes) {
                match pin.domain {
                    dunbrec_core::PinDomain::DigitalIn => inputs.push(match element.kind {
                        ComponentKind::LogicIc {
                            part: dunbrec_core::LogicIc::Hc14,
                        } => InputSense {
                            p: node,
                            n: NodeId::GROUND,
                            rise: HC14_RISE,
                            fall: HC14_FALL,
                        },
                        _ => InputSense::logic(node, &CMOS_5V),
                    }),
                    dunbrec_core::PinDomain::DigitalOut => {
                        drivers.push(devices.len());
                        output_nodes.push(Some(node));
                        devices.push(Box::new(DigitalDriver::new(
                            format!("{}:{}", element.designator, pin.name),
                            node,
                            CMOS_5V,
                        )));
                        slots.push((None, None));
                    }
                    dunbrec_core::PinDomain::Analog | dunbrec_core::PinDomain::DigitalIo => {}
                }
            }
            digital.push(PartSpec {
                element: index,
                kind: element.kind.clone(),
                inputs,
                drivers,
                output_nodes,
            });
        }

        let displays = netlist
            .elements
            .iter()
            .enumerate()
            .filter(|(_, e)| e.kind.led_segments().is_some())
            .map(|(index, e)| (index, e.kind.clone()))
            .collect();
        let mut circuit = Circuit {
            displays,
            devices,
            node_names,
            branch_owners,
            shunted: Vec::new(),
            warnings: Vec::new(),
            temperature: celsius,
            slots,
            digital,
            mcus,
            sources: netlist.sources.clone(),
        };
        circuit.check_topology(&netlist.unused_nets())?;
        Ok(circuit)
    }

    pub fn node_count(&self) -> usize {
        self.node_names.len()
    }

    pub fn node_name(&self, n: NodeId) -> &str {
        &self.node_names[n.0]
    }

    /// True if the circuit contains microcontrollers.
    pub fn has_mcus(&self) -> bool {
        !self.mcus.is_empty()
    }

    pub fn warnings(&self) -> &[SimWarning] {
        &self.warnings
    }

    /// Rebuild device `index` from `element` (same nodes, new parameters).
    /// Returns `Ok(false)` if the new device would need a different number
    /// of branches or internal nodes; nothing is changed in that case.
    pub(crate) fn replace_device(
        &mut self,
        index: usize,
        element: &Element,
        models: &ModelLibrary,
    ) -> Result<bool, SimError> {
        let old = &self.devices[index];
        let _built_at = AtTemperature::new(self.temperature);
        let mut new = make_device(element, models)?;
        if new.branch_count() != old.branch_count()
            || new.internal_nodes().len() != old.internal_nodes().len()
        {
            return Ok(false);
        }
        let (branch, internal) = self.slots[index];
        if let Some(b) = branch {
            new.assign_branches(b);
        }
        if let Some(n) = internal {
            new.assign_internal_nodes(n);
        }
        self.devices[index] = new;
        Ok(true)
    }

    /// True if any device needs Newton-Raphson iteration.
    pub fn is_nonlinear(&self) -> bool {
        self.devices.iter().any(|d| d.is_nonlinear())
    }

    pub(crate) fn unknown_count(&self) -> usize {
        node_rows(self.node_count()) + self.branch_owners.len()
    }

    /// Build the MNA system for `ctx`, linearised around `iterate`, and
    /// solve it into `x`. All slices and `matrix` must be sized to
    /// [`unknown_count`](Self::unknown_count).
    pub(crate) fn solve_linearised(
        &self,
        ctx: &StampContext,
        iterate: &[f64],
        matrix: &mut DenseMatrix,
        x: &mut [f64],
        solver: &mut dyn LinearSolver,
    ) -> Result<(), SimError> {
        matrix.clear();
        x.fill(0.0);
        {
            let rows = node_rows(self.node_count());
            let mut s = Stamper::new(matrix, x, rows, iterate);
            for d in &self.devices {
                d.stamp(&mut s, ctx);
            }
            for &node in &self.shunted {
                s.conductance(node, NodeId::GROUND, FLOATING_SHUNT);
            }
            if ctx.gmin > 0.0 {
                for n in 1..self.node_count() {
                    s.conductance(NodeId(n), NodeId::GROUND, ctx.gmin);
                }
            }
        }
        solver.solve(matrix, x).map_err(|e| SimError::Singular {
            unknown: self.describe_unknown(e.index),
        })
    }

    /// Human-readable name of an unknown (matrix row/column).
    pub(crate) fn describe_unknown(&self, index: usize) -> String {
        let rows = node_rows(self.node_count());
        if index < rows {
            format!("node {}", self.node_names[index + 1])
        } else {
            format!("the current through {}", self.branch_owners[index - rows])
        }
    }

    /// Fail on circuits with no solution, and tie down nodes with no DC path
    /// to ground, saying so unless nothing was meant to be joined to them
    /// (`unused`).
    fn check_topology(&mut self, unused: &HashSet<NodeId>) -> Result<(), SimError> {
        let n = self.node_count();

        // Voltage loops: adding a voltage constraint between two nodes that
        // are already linked by voltage constraints closes a loop.
        let mut dsu = Dsu::new(n);
        for d in &self.devices {
            for (a, b) in d.voltage_constraints() {
                if !dsu.union(a.0, b.0) {
                    return Err(SimError::VoltageLoop {
                        designator: d.designator().to_string(),
                    });
                }
            }
        }

        // Nodes with no DC path to ground.
        let mut dsu = Dsu::new(n);
        for d in &self.devices {
            for (a, b) in d.dc_paths() {
                dsu.union(a.0, b.0);
            }
        }
        let ground = dsu.find(0);
        let floating: BTreeSet<usize> = (1..n).filter(|&i| dsu.find(i) != ground).collect();
        if floating.is_empty() {
            return Ok(());
        }

        // A current source feeding a floating node has nowhere to send its
        // current: no DC solution exists.
        for d in &self.devices {
            let stranded: Vec<String> = d
                .current_injections()
                .into_iter()
                .filter(|node| floating.contains(&node.0))
                .map(|node| self.node_names[node.0].clone())
                .collect();
            if !stranded.is_empty() {
                return Err(SimError::CurrentSourceNoReturn {
                    designator: d.designator().to_string(),
                    nodes: stranded,
                });
            }
        }

        // Otherwise (e.g. nodes between series capacitors) tie them to
        // ground with a very large resistor, as SPICE's rshunt option does.
        self.shunted = floating.iter().map(|&i| NodeId(i)).collect();
        // Nothing is said of a group of nodes that holds only unused pins,
        // and the internal nodes between them.
        let (mut quiet, mut used) = (HashSet::new(), HashSet::new());
        for &i in &floating {
            if unused.contains(&NodeId(i)) {
                quiet.insert(dsu.find(i));
            } else if !self.node_names[i].contains('#') {
                used.insert(dsu.find(i));
            }
        }
        let nodes: Vec<String> = floating
            .iter()
            .filter(|&&i| {
                let group = dsu.find(i);
                used.contains(&group) || !quiet.contains(&group)
            })
            .map(|&i| self.node_names[i].clone())
            .collect();
        if !nodes.is_empty() {
            self.warnings.push(SimWarning::FloatingNodes { nodes });
        }
        Ok(())
    }
}

/// Comparator hysteresis of the 555's threshold and trigger inputs (V).
const TIMER555_HYSTERESIS: f64 = 1e-3;
/// The 555's RESET pin clears it below about 0.7 V (rising and falling
/// switching points, V).
const TIMER555_RESET: (f64, f64) = (0.8, 0.6);
/// The same for the TLC555, about 1.1 V.
const TLC555_RESET: (f64, f64) = (1.2, 1.0);

/// The LM393 counts as powered above these supply voltages (rising and
/// falling, V); below, its output is let go.
const LM393_POWERED: (f64, f64) = (1.9, 1.8);

/// The logic half of an LM393 comparator: it compares its inputs, and its
/// output transistor, returned for the caller to add to the circuit as device
/// `driver`, conducts while `in-` is above `in+`.
fn lm393_logic(index: usize, element: &Element, driver: usize) -> (PartSpec, SwitchDriver) {
    let pin = |name: &str| {
        let i = LM393_PORTS
            .iter()
            .position(|&p| p == name)
            .expect("LM393 pin");
        element.nodes[i]
    };
    let inputs = vec![
        InputSense::comparator(pin("in+"), pin("in-"), TIMER555_HYSTERESIS),
        InputSense {
            p: pin("V+"),
            n: pin("V-"),
            rise: LM393_POWERED.0,
            fall: LM393_POWERED.1,
        },
    ];
    let switch = SwitchDriver::new(
        format!("{}:out", element.designator),
        (pin("out"), pin("V-")),
        (LM393_R_ON, TIMER555_R_OFF),
        LM393_EDGE,
        CMOS_5V,
    );
    let spec = PartSpec {
        element: index,
        kind: element.kind.clone(),
        inputs,
        drivers: vec![driver],
        output_nodes: vec![None],
    };
    (spec, switch)
}

/// The logic half of a 555 placed as element `index`, whose analog half is
/// `device` (a [`Composite`] of [`timer555`] or [`tlc555`]): the trigger comparator (high
/// while TRIG is below the 1/3 VCC tap), the threshold comparator (high while
/// THR is above CTRL, 2/3 VCC), the RESET input, and three switches — output
/// to the high-side supply, output to GND, and DIS to GND. The switches are
/// returned for the caller to add to the circuit, in that order, starting at
/// device index `first_driver` (the present device count).
fn timer555_logic(
    index: usize,
    element: &Element,
    device: &dyn Device,
    (_, first_internal): (Option<BranchId>, Option<NodeId>),
    first_driver: usize,
) -> (PartSpec, Vec<SwitchDriver>) {
    let pin = |name: &str| {
        let i = TIMER555_PORTS
            .iter()
            .position(|&p| p == name)
            .expect("555 pin");
        element.nodes[i]
    };
    let internal = |name: &str| {
        let k = device
            .internal_nodes()
            .iter()
            .position(|n| n == name)
            .expect("555 internal net");
        NodeId(first_internal.expect("555 has internal nets").0 + k)
    };
    let (gnd, out) = (pin("GND"), pin("OUT"));
    let reset = match element.kind {
        ComponentKind::Tlc555 => TLC555_RESET,
        _ => TIMER555_RESET,
    };
    let inputs = vec![
        InputSense::comparator(internal("mid"), pin("TRIG"), TIMER555_HYSTERESIS),
        InputSense::comparator(pin("THR"), pin("CTRL"), TIMER555_HYSTERESIS),
        InputSense {
            p: pin("RESET"),
            n: gnd,
            rise: reset.0,
            fall: reset.1,
        },
    ];
    // The bipolar chip's output stops short of VCC; the CMOS one reaches it.
    let (high, r_on, edge) = match element.kind {
        ComponentKind::Tlc555 => (pin("VCC"), TLC555_R_ON, TLC555_EDGE),
        _ => (internal("high"), TIMER555_R_ON, TIMER555_EDGE),
    };
    let paths = [
        ("out-high", high, out),
        ("out-low", out, gnd),
        ("discharge", pin("DIS"), gnd),
    ];
    let switches: Vec<SwitchDriver> = paths
        .iter()
        .zip(r_on)
        .map(|(&(what, a, b), r_on)| {
            SwitchDriver::new(
                format!("{}:{what}", element.designator),
                (a, b),
                (r_on, TIMER555_R_OFF),
                edge,
                CMOS_5V,
            )
        })
        .collect();
    let spec = PartSpec {
        element: index,
        kind: element.kind.clone(),
        inputs,
        drivers: (first_driver..first_driver + switches.len()).collect(),
        // Only the high side reads as the output's logic level.
        output_nodes: vec![Some(out), None, None],
    };
    (spec, switches)
}

/// Comparator hysteresis of the CD4066B's control pins (V).
const CD4066_HYSTERESIS: f64 = 0.1;

/// The logic half of a CD4066B placed as element `index`: each control pin
/// is compared with the half-supply net, and drives a switch between its
/// signal pins.
fn cd4066_logic(
    index: usize,
    element: &Element,
    r_on: f64,
    device: &dyn Device,
    (_, first_internal): (Option<BranchId>, Option<NodeId>),
    first_driver: usize,
) -> Result<(PartSpec, Vec<SwitchDriver>), SimError> {
    let r_on = check_positive(element, "on resistance", r_on)?;
    let mid = {
        let k = device
            .internal_nodes()
            .iter()
            .position(|n| n == "mid")
            .expect("CD4066 internal net");
        NodeId(first_internal.expect("CD4066 has an internal net").0 + k)
    };
    let mut inputs = Vec::new();
    let mut switches = Vec::new();
    for (k, &(a, b, control)) in dunbrec_core::CD4066_SWITCHES.iter().enumerate() {
        inputs.push(InputSense::comparator(
            element.nodes[control],
            mid,
            CD4066_HYSTERESIS,
        ));
        switches.push(SwitchDriver::new(
            format!("{}:{}", element.designator, (b'A' + k as u8) as char),
            (element.nodes[a], element.nodes[b]),
            (r_on, CD4066_R_OFF),
            CD4066_EDGE,
            CMOS_5V,
        ));
    }
    let spec = PartSpec {
        element: index,
        kind: element.kind.clone(),
        inputs,
        drivers: (first_driver..first_driver + switches.len()).collect(),
        output_nodes: vec![None; switches.len()],
    };
    Ok((spec, switches))
}

/// The eight channels of a 74HC4051 placed as element `index`: its address
/// and enable are read against half its supply.
fn hc4051_logic(
    index: usize,
    element: &Element,
    r_on: f64,
    device: &dyn Device,
    (_, first_internal): (Option<BranchId>, Option<NodeId>),
    first_driver: usize,
) -> (PartSpec, Vec<SwitchDriver>) {
    let mid = {
        let k = device
            .internal_nodes()
            .iter()
            .position(|n| n == "mid")
            .expect("74HC4051 internal net");
        NodeId(first_internal.expect("74HC4051 has an internal net").0 + k)
    };
    // Pins: Z, S0, S1, S2, /E, VCC, GND, VEE, Y0 to Y7.
    let inputs = (1..=4)
        .map(|pin| InputSense::comparator(element.nodes[pin], mid, CD4066_HYSTERESIS))
        .collect();
    let switches: Vec<SwitchDriver> = (0..8)
        .map(|k| {
            SwitchDriver::new(
                format!("{}:Y{k}", element.designator),
                (element.nodes[0], element.nodes[8 + k]),
                (r_on, CD4066_R_OFF),
                CD4066_EDGE,
                CMOS_5V,
            )
        })
        .collect();
    let spec = PartSpec {
        element: index,
        kind: element.kind.clone(),
        inputs,
        drivers: (first_driver..first_driver + switches.len()).collect(),
        output_nodes: vec![None; switches.len()],
    };
    (spec, switches)
}

/// What a MAX7219's digit output has in its way (Ω): with 40 mA in each of
/// eight segments it holds its digit about half a volt up.
const MAX7219_DIGIT_R: f64 = 1.5;

/// The contacts of a relay placed as element `index`, whose coil is
/// `device` (a [`RelayCoil`]): one input reads the voltage across the coil's
/// resistance, one the same the other way round, and each contact is a switch
/// between its two pins, in [`RelayForm::contacts`] order.
fn relay_logic(
    index: usize,
    element: &Element,
    device: &dyn Device,
    (_, first_internal): (Option<BranchId>, Option<NodeId>),
    first_driver: usize,
) -> Result<(PartSpec, Vec<SwitchDriver>), SimError> {
    let ComponentKind::Relay {
        form,
        pull_in,
        drop_out,
        operate_time,
        release_time,
        ..
    } = element.kind
    else {
        unreachable!("only relays come here");
    };
    let pull_in = check_positive(element, "pull-in voltage", pull_in)?;
    let drop_out = check_positive(element, "drop-out voltage", drop_out)?;
    if drop_out >= pull_in {
        return Err(invalid(
            element,
            "the drop-out voltage must be below the pull-in voltage",
        ));
    }
    check_positive(element, "operate time", operate_time)?;
    check_positive(element, "release time", release_time)?;
    debug_assert_eq!(device.internal_nodes(), [COIL_NET]);
    let (p, middle) = (
        element.nodes[0],
        first_internal.expect("a relay coil has an internal net"),
    );
    let sense = |p, n| InputSense {
        p,
        n,
        rise: pull_in,
        fall: drop_out,
    };
    let switches: Vec<SwitchDriver> = form
        .contacts()
        .map(|(a, b, _)| {
            let pins = element.kind.pins();
            SwitchDriver::new(
                format!("{}:{}-{}", element.designator, pins[a].name, pins[b].name),
                (element.nodes[a], element.nodes[b]),
                (RELAY_R_ON, RELAY_R_OFF),
                RELAY_EDGE,
                CMOS_5V,
            )
        })
        .collect();
    let spec = PartSpec {
        element: index,
        kind: element.kind.clone(),
        inputs: vec![sense(p, middle), sense(middle, p)],
        drivers: (first_driver..first_driver + switches.len()).collect(),
        output_nodes: vec![None; switches.len()],
    };
    Ok((spec, switches))
}

/// How long a relay's contact takes to change between open and closed as it
/// parts or touches (s).
const RELAY_EDGE: f64 = 1e-6;

fn invalid(e: &Element, message: impl Into<String>) -> SimError {
    SimError::InvalidParameter {
        designator: e.designator.clone(),
        message: message.into(),
    }
}

fn check_finite(e: &Element, what: &str, v: f64) -> Result<f64, SimError> {
    if v.is_finite() {
        Ok(v)
    } else {
        Err(invalid(e, format!("{what} must be a finite number")))
    }
}

fn check_positive(e: &Element, what: &str, v: f64) -> Result<f64, SimError> {
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(invalid(e, format!("{what} must be greater than zero")))
    }
}

/// A frequency the simulator can follow: above zero, and no higher than
/// [`MAX_FREQUENCY`].
fn check_frequency(e: &Element, what: &str, hz: f64) -> Result<f64, SimError> {
    // Not a number, and infinity, fail the test too.
    if hz > 0.0 && hz <= MAX_FREQUENCY {
        Ok(hz)
    } else {
        Err(invalid(
            e,
            format!("{what} must be above 0 and at most 100 MHz"),
        ))
    }
}

fn controlled_pins(e: &Element) -> ControlledPins {
    ControlledPins {
        out_p: e.nodes[0],
        out_n: e.nodes[1],
        ctrl_p: e.nodes[2],
        ctrl_n: e.nodes[3],
    }
}

pub(crate) fn make_device(e: &Element, models: &ModelLibrary) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    Ok(match &e.kind {
        ComponentKind::Ground | ComponentKind::Junction => {
            unreachable!("ground symbols and junctions do not produce netlist elements")
        }
        kind @ (ComponentKind::Gate { .. }
        | ComponentKind::Inverter { .. }
        | ComponentKind::DFlipFlop { .. }
        | ComponentKind::Counter4 { .. }
        | ComponentKind::Clock { .. }
        | ComponentKind::LogicSwitch { .. }
        | ComponentKind::LogicLed
        | ComponentKind::Hc595
        | ComponentKind::LogicIc { .. }) => {
            if let ComponentKind::Clock { frequency, duty } = kind {
                check_frequency(e, "frequency", *frequency)?;
                if !(0.0 < *duty && *duty < 1.0) {
                    return Err(invalid(e, "duty cycle must be between 0 and 1"));
                }
            }
            Box::new(NullDevice { name })
        }
        &ComponentKind::Max7219 { segment_current } => {
            check_positive(e, "segment current", segment_current)?;
            Box::new(NullDevice { name })
        }
        ComponentKind::Uln2003 => {
            let model = dunbrec_core::uln2003_circuit().into();
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        ComponentKind::Scr => {
            let model = dunbrec_core::scr_circuit().into();
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        ComponentKind::Triac => {
            let model = dunbrec_core::triac_circuit().into();
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        ComponentKind::BridgeRectifier => {
            let model = dunbrec_core::bridge_circuit().into();
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        ComponentKind::Tl431 => {
            let model = dunbrec_core::tl431_circuit().into();
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        ComponentKind::Subcircuit(part) => {
            let model = crate::macromodel::MacroModel::from(part.as_ref());
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        &ComponentKind::Hc4051 { r_on } => {
            check_positive(e, "on resistance", r_on)?;
            Box::new(Composite::new(name, hc4051(), &e.nodes)?)
        }
        ComponentKind::Mcu { clock, .. } => {
            check_frequency(e, "clock frequency", *clock)?;
            Box::new(NullDevice { name })
        }
        ComponentKind::OpAmp { part } => op_amp(e, part)?,
        ComponentKind::Timer555 => Box::new(Composite::new(name, timer555(), &e.nodes)?),
        ComponentKind::Tlc555 => Box::new(Composite::new(name, tlc555(), &e.nodes)?),
        ComponentKind::Lm393 => Box::new(Composite::new(name, lm393(), &e.nodes)?),
        ComponentKind::Lm386 => Box::new(Composite::new(name, lm386(), &e.nodes)?),
        ComponentKind::Lm7805 => Box::new(Composite::new(name, lm7805(), &e.nodes)?),
        ComponentKind::Lm317 => Box::new(Composite::new(name, lm317(), &e.nodes)?),
        &ComponentKind::Regulator { part } => {
            let model = dunbrec_core::regulator_circuit(part).into();
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        &ComponentKind::Electrolytic {
            capacitance,
            initial_voltage,
            ..
        } => capacitor(e, capacitance, initial_voltage)?,
        &ComponentKind::Connector { form, plug } => connector(e, form, plug)?,
        &ComponentKind::Microphone {
            amplitude,
            frequency,
        } => microphone(e, amplitude, frequency)?,
        ComponentKind::Speaker { impedance } => {
            let impedance = check_positive(e, "impedance", *impedance)?;
            Box::new(Composite::new(name, speaker(impedance), &e.nodes)?)
        }
        ComponentKind::Lamp { voltage, current } => {
            check_positive(e, "rated voltage", *voltage)?;
            check_positive(e, "rated current", *current)?;
            resistor(e, e.kind.load_resistance().expect("a load"))?
        }
        ComponentKind::Buzzer { voltage } => {
            check_positive(e, "rated voltage", *voltage)?;
            resistor(e, e.kind.load_resistance().expect("a load"))?
        }
        &ComponentKind::DcMotor {
            resistance,
            inductance,
        } => {
            check_positive(e, "resistance", resistance)?;
            check_positive(e, "inductance", inductance)?;
            Box::new(Composite::new(
                name,
                dc_motor(resistance, inductance),
                &e.nodes,
            )?)
        }
        ComponentKind::Cd4066 { r_on } => {
            check_positive(e, "on resistance", *r_on)?;
            Box::new(Composite::new(name, cd4066(), &e.nodes)?)
        }
        ComponentKind::Resistor { resistance } => resistor(e, *resistance)?,
        // As it is lit, or as warm as the circuit is.
        ComponentKind::Ldr { lux } => {
            check_positive(e, "light", *lux)?;
            let ohms = e.kind.sensor_resistance(0.0).expect("a sensor");
            resistor(e, ohms)?
        }
        &ComponentKind::Thermistor { r25, beta } => {
            check_positive(e, "resistance at 25 °C", r25)?;
            check_positive(e, "beta", beta)?;
            let celsius = crate::semiconductor::building_celsius();
            let ohms = e.kind.sensor_resistance(celsius).expect("a sensor");
            resistor(e, ohms)?
        }
        &ComponentKind::Fuse { rating, r_on } => {
            check_positive(e, "rating", rating)?;
            check_positive(e, "resistance", r_on)?;
            Box::new(crate::fuse::Fuse {
                name,
                p: e.nodes[0],
                n: e.nodes[1],
                rating,
                r_on,
                heat: Default::default(),
            })
        }
        ComponentKind::MultiSwitch {
            form,
            thrown,
            r_on,
            r_off,
        } => multi_switch(e, *form, *thrown, *r_on, *r_off)?,
        &ComponentKind::DipSwitch {
            ways,
            closed,
            r_on,
            r_off,
        } => {
            check_positive(e, "on resistance", r_on)?;
            check_positive(e, "off resistance", r_off)?;
            Box::new(Composite::new(
                name,
                dip_switch(ways, closed, r_on, r_off),
                &e.nodes,
            )?)
        }
        ComponentKind::Switch {
            closed,
            r_on,
            r_off,
            ..
        } => switch(e, *closed, *r_on, *r_off)?,
        &ComponentKind::Relay {
            coil_voltage,
            coil_resistance,
            coil_inductance,
            ..
        } => relay_coil(e, coil_voltage, coil_resistance, coil_inductance)?,
        ComponentKind::Potentiometer { resistance, wiper } => {
            potentiometer(e, *resistance, *wiper)?
        }
        ComponentKind::Capacitor {
            capacitance,
            initial_voltage,
        } => capacitor(e, *capacitance, *initial_voltage)?,
        ComponentKind::Inductor {
            inductance,
            initial_current,
            resistance,
        } => inductor(e, *inductance, *initial_current, *resistance)?,
        &ComponentKind::VariableCapacitor {
            minimum,
            maximum,
            setting,
        } => variable_capacitor(e, minimum, maximum, setting)?,
        ComponentKind::Antenna { stations } => antenna(e, stations)?,
        &ComponentKind::Earphone { capacitance } => {
            let farads = check_positive(e, "capacitance", capacitance)?;
            Box::new(Composite::new(name, earphone(farads), &e.nodes)?)
        }
        &ComponentKind::Transformer {
            ratio,
            primary_inductance,
            coupling,
            primary_resistance,
            secondary_resistance,
            ..
        } => transformer(
            e,
            ratio,
            primary_inductance,
            coupling,
            primary_resistance,
            secondary_resistance,
        )?,
        ComponentKind::VoltageSource { waveform } => voltage_source(e, waveform)?,
        ComponentKind::CurrentSource { waveform } => current_source(e, waveform)?,
        ComponentKind::Vcvs { gain } => Box::new(Vcvs {
            name,
            pins: controlled_pins(e),
            gain: check_finite(e, "gain", *gain)?,
            branch: None,
        }),
        ComponentKind::Vccs { transconductance } => Box::new(Vccs {
            name,
            pins: controlled_pins(e),
            transconductance: check_finite(e, "transconductance", *transconductance)?,
        }),
        ComponentKind::Ccvs { transresistance } => Box::new(Ccvs {
            name,
            pins: controlled_pins(e),
            transresistance: check_finite(e, "transresistance", *transresistance)?,
            branch: None,
        }),
        ComponentKind::Cccs { gain } => Box::new(Cccs {
            name,
            pins: controlled_pins(e),
            gain: check_finite(e, "gain", *gain)?,
            branch: None,
        }),
        ComponentKind::Diode { model } => diode(e, models, model)?,
        ComponentKind::Led { colour } => {
            let p = DiodeParams::from_model(&colour.model());
            Box::new(Diode::new(name, node(0), node(1), p).folded())
        }
        kind @ (ComponentKind::LedBar { .. }
        | ComponentKind::SevenSegment { .. }
        | ComponentKind::RgbLed { .. }
        | ComponentKind::FourDigit { .. }) => {
            let model = led_display(kind).expect("a display has LEDs");
            Box::new(Composite::new(name, model, &e.nodes)?)
        }
        ComponentKind::Bjt { polarity, model } => bipolar(e, models, *polarity, model)?,
        &ComponentKind::OptoCoupler { ratio } => {
            let ratio = check_positive(e, "current transfer ratio", ratio)?;
            Box::new(OptoCoupler::new(
                name,
                [node(0), node(1), node(2), node(3)],
                ratio,
            ))
        }
        ComponentKind::Mosfet { polarity, model } => mosfet(e, models, *polarity, model)?,
        ComponentKind::Jfet { polarity, model } => jfet(e, models, *polarity, model)?,
    })
}

/// An op-amp, as the model of its part.
fn op_amp(e: &Element, part: &str) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let model = opamp(part).ok_or_else(|| {
        invalid(
            e,
            format!(
                "no built-in op-amp model '{part}' (available: {})",
                dunbrec_core::OPAMP_PARTS.join(", ")
            ),
        )
    })?;
    Ok(Box::new(Composite::new(name, model, &e.nodes)?))
}

/// An electret microphone.
fn microphone(e: &Element, amplitude: f64, frequency: f64) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let frequency = check_positive(e, "frequency", frequency)?;
    if !(0.0..=MICROPHONE_CURRENT).contains(&amplitude) {
        return Err(invalid(
            e,
            "the signal must be from nothing to 400 µA, all the microphone draws",
        ));
    }
    Ok(Box::new(Microphone {
        name,
        plus: node(0),
        minus: node(1),
        amplitude,
        frequency,
        time: 0.0,
    }))
}

/// A resistor.
fn resistor(e: &Element, resistance: f64) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let r = check_finite(e, "resistance", resistance)?;
    if r == 0.0 {
        return Err(invalid(e, "resistance must not be zero"));
    }
    Ok(Box::new(Resistor {
        name,
        p: node(0),
        n: node(1),
        resistance: r,
    }))
}

/// A switch with more than one contact.
fn multi_switch(
    e: &Element,
    form: SwitchForm,
    thrown: bool,
    r_on: f64,
    r_off: f64,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let r_on = check_positive(e, "on resistance", r_on)?;
    let r_off = check_positive(e, "off resistance", r_off)?;
    Ok(Box::new(SwitchContacts {
        name,
        contacts: form
            .contacts()
            .iter()
            .map(|&(a, b, when)| (node(a), node(b), if thrown == when { r_on } else { r_off }))
            .collect(),
    }))
}

/// A switch or push button, as a resistance.
fn switch(e: &Element, closed: bool, r_on: f64, r_off: f64) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let r_on = check_positive(e, "on resistance", r_on)?;
    let r_off = check_positive(e, "off resistance", r_off)?;
    Ok(Box::new(Resistor {
        name,
        p: node(0),
        n: node(1),
        resistance: if closed { r_on } else { r_off },
    }))
}

/// A relay's coil; its contacts are added by [`relay_logic`].
fn relay_coil(
    e: &Element,
    coil_voltage: f64,
    coil_resistance: f64,
    coil_inductance: f64,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    check_positive(e, "coil voltage", coil_voltage)?;
    Ok(Box::new(RelayCoil::new(
        name,
        node(0),
        node(1),
        check_positive(e, "coil resistance", coil_resistance)?,
        check_positive(e, "coil inductance", coil_inductance)?,
    )))
}

/// A potentiometer.
fn potentiometer(e: &Element, resistance: f64, wiper: f64) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let resistance = check_positive(e, "resistance", resistance)?;
    if !(0.0..=1.0).contains(&wiper) {
        return Err(invalid(e, "wiper position must be between 0 and 1"));
    }
    Ok(Box::new(Potentiometer {
        name,
        a: node(0),
        b: node(1),
        w: node(2),
        resistance,
        wiper,
    }))
}

/// A connector, with what is plugged into it.
fn connector(e: &Element, form: ConnectorForm, plug: Plug) -> Result<Box<dyn Device>, SimError> {
    match plug {
        Plug::Nothing => {}
        Plug::Load { ohms } => {
            check_positive(e, "load resistance", ohms)?;
        }
        Plug::Supply { volts, ohms, .. } | Plug::Split { volts, ohms, .. } => {
            check_finite(e, "voltage", volts)?;
            check_positive(e, "supply resistance", ohms)?;
        }
    }
    let name = e.designator.clone();
    let circuit = dunbrec_core::connector_circuit(form, plug);
    Ok(if circuit.elements.is_empty() {
        Box::new(NullDevice { name })
    } else {
        Box::new(Composite::new(name, circuit.into(), &e.nodes)?)
    })
}

/// A capacitor.
fn capacitor(
    e: &Element,
    capacitance: f64,
    initial_voltage: Option<f64>,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let ic = initial_voltage
        .map(|v| check_finite(e, "initial voltage", v))
        .transpose()?;
    Ok(Box::new(Capacitor::new(
        name,
        node(0),
        node(1),
        check_positive(e, "capacitance", capacitance)?,
        ic,
    )))
}

/// A coil and the resistance of its wire.
fn inductor(
    e: &Element,
    inductance: f64,
    initial_current: Option<f64>,
    resistance: f64,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let ic = initial_current
        .map(|i| check_finite(e, "initial current", i))
        .transpose()?;
    if !(resistance.is_finite() && resistance >= 0.0) {
        return Err(invalid(e, "wire resistance must not be below zero"));
    }
    let coil = Inductor::new(
        name,
        node(0),
        node(1),
        check_positive(e, "inductance", inductance)?,
        ic,
    );
    Ok(Box::new(coil.with_resistance(resistance)))
}

/// A variable capacitor, as it is set.
fn variable_capacitor(
    e: &Element,
    minimum: f64,
    maximum: f64,
    setting: f64,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    check_positive(e, "least capacitance", minimum)?;
    check_positive(e, "most capacitance", maximum)?;
    if maximum < minimum {
        return Err(invalid(
            e,
            "the most capacitance must not be below the least",
        ));
    }
    if !(0.0..=1.0).contains(&setting) {
        return Err(invalid(e, "the setting must be between 0 and 1"));
    }
    let now = e.kind.variable_capacitance().expect("a variable capacitor");
    Ok(Box::new(Capacitor::new(name, node(0), node(1), now, None)))
}

/// An aerial and its stations.
fn antenna(e: &Element, stations: &[Station]) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    if stations.len() > MAX_STATIONS {
        return Err(invalid(e, format!("at most {MAX_STATIONS} stations")));
    }
    for station in stations {
        check_frequency(e, "station frequency", station.frequency)?;
        check_frequency(e, "station tone", station.tone)?;
        if !(station.amplitude.is_finite() && station.amplitude >= 0.0) {
            return Err(invalid(e, "a station's strength must not be below zero"));
        }
        if !(0.0..=1.0).contains(&station.depth) {
            return Err(invalid(e, "a station's depth must be between 0 and 1"));
        }
    }
    Ok(Box::new(Antenna::new(name, node(0), stations.to_vec())))
}

/// A transformer, as coupled windings.
fn transformer(
    e: &Element,
    ratio: f64,
    primary_inductance: f64,
    coupling: f64,
    primary_resistance: f64,
    secondary_resistance: f64,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    check_positive(e, "turns ratio", ratio)?;
    check_positive(e, "primary inductance", primary_inductance)?;
    if !(coupling > 0.0 && coupling <= 1.0) {
        return Err(invalid(e, "coupling must be above 0 and at most 1"));
    }
    for (what, r) in [
        ("primary resistance", primary_resistance),
        ("secondary resistance", secondary_resistance),
    ] {
        if !(r.is_finite() && r >= 0.0) {
            return Err(invalid(e, format!("{what} must not be below zero")));
        }
    }
    let mut windings = Vec::new();
    for w in e.kind.windings() {
        // Extreme ratios can take the secondary out of range.
        let inductance = check_positive(e, "winding inductance", w.inductance)?;
        let (p, n) = (node(w.pins.0), node(w.pins.1));
        windings.push((p, n, inductance, w.resistance));
    }
    Ok(Box::new(CoupledWindings::new(name, &windings, coupling)))
}

/// A voltage source.
fn voltage_source(e: &Element, waveform: &Waveform) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    check_finite(e, "source value", waveform.dc_value())?;
    Ok(Box::new(VoltageSource {
        name,
        p: node(0),
        n: node(1),
        waveform: waveform.clone(),
        branch: None,
    }))
}

/// A current source.
fn current_source(e: &Element, waveform: &Waveform) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    check_finite(e, "source value", waveform.dc_value())?;
    Ok(Box::new(CurrentSource {
        name,
        input: node(0),
        output: node(1),
        waveform: waveform.clone(),
        time: 0.0,
    }))
}

/// A diode.
fn diode(e: &Element, models: &ModelLibrary, model: &str) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let p = DiodeParams::from_model(lookup(e, models, model)?);
    if !(p.is > 0.0 && p.n > 0.0 && p.rs >= 0.0) {
        return Err(invalid(e, "diode model needs IS > 0, N > 0 and RS >= 0"));
    }
    Ok(Box::new(Diode::new(name, node(0), node(1), p)))
}

/// A bipolar transistor.
fn bipolar(
    e: &Element,
    models: &ModelLibrary,
    polarity: Polarity,
    model: &str,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let p = BjtParams::from_model(lookup(e, models, model)?);
    let positive = [p.is, p.bf, p.br, p.nf, p.nr, p.ne, p.nc];
    let not_positive = |v: &f64| v.is_nan() || *v <= 0.0;
    let negative = |r: &f64| r.is_nan() || *r < 0.0;
    if positive.iter().any(not_positive) || [p.rb, p.rc, p.re].iter().any(negative) {
        return Err(invalid(
            e,
            "BJT model needs IS, BF, BR, NF, NR, NE, NC > 0 and RB, RC, RE >= 0",
        ));
    }
    Ok(Box::new(Bjt::new(
        name,
        [node(0), node(1), node(2)],
        polarity == Polarity::N,
        p,
    )))
}

/// A MOSFET.
fn mosfet(
    e: &Element,
    models: &ModelLibrary,
    polarity: Polarity,
    model: &str,
) -> Result<Box<dyn Device>, SimError> {
    let name = e.designator.clone();
    let node = |i: usize| e.nodes[i];
    let p = MosfetParams::from_model(lookup(e, models, model)?);
    if !(p.kp > 0.0 && p.w_over_l > 0.0 && p.rd >= 0.0 && p.rs >= 0.0) {
        return Err(invalid(
            e,
            "MOSFET model needs KP > 0, W/L > 0 and RD, RS >= 0",
        ));
    }
    Ok(Box::new(Mosfet::new(
        name,
        [node(0), node(1), node(2)],
        polarity == Polarity::N,
        p,
    )))
}

/// A junction FET.
fn jfet(
    e: &Element,
    models: &ModelLibrary,
    polarity: Polarity,
    model: &str,
) -> Result<Box<dyn Device>, SimError> {
    let p = JfetParams::from_model(lookup(e, models, model)?);
    if !(p.beta > 0.0 && p.rd >= 0.0 && p.rs >= 0.0 && p.is > 0.0) {
        return Err(invalid(
            e,
            "JFET model needs BETA > 0, IS > 0 and RD, RS >= 0",
        ));
    }
    Ok(Box::new(Jfet::new(
        e.designator.clone(),
        [e.nodes[0], e.nodes[1], e.nodes[2]],
        polarity == Polarity::N,
        p,
    )))
}

fn lookup<'m>(
    e: &Element,
    models: &'m ModelLibrary,
    name: &str,
) -> Result<&'m dunbrec_core::DeviceModel, SimError> {
    models
        .get(name)
        .ok_or_else(|| invalid(e, format!("model '{name}' not found")))
}

struct Dsu(Vec<usize>);

impl Dsu {
    fn new(n: usize) -> Self {
        Self((0..n).collect())
    }
    fn find(&mut self, mut x: usize) -> usize {
        while self.0[x] != x {
            self.0[x] = self.0[self.0[x]];
            x = self.0[x];
        }
        x
    }
    /// Returns false if `a` and `b` were already in the same set.
    fn union(&mut self, a: usize, b: usize) -> bool {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra == rb {
            return false;
        }
        self.0[rb] = ra;
        true
    }
}
