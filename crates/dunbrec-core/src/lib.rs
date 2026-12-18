//! Core circuit data model for Dunbrec.
//!
//! * [`units`]: engineering value parsing/formatting (`4k7`, `10uF`).
//! * [`schematic`]: the graphical schematic (components, wires, labels).
//! * [`chips`]: the circuits inside chips, for simulation and SPICE export.
//! * [`models`]: device model parameter sets (`.model` cards).
//! * [`parts`]: models of real parts (2N3904, 1N4148, ...).
//! * [`netlist`]: converts a schematic into the node/element form the
//!   simulator consumes, with diagnostics for the editor to display.

pub mod calc;
pub mod chips;
pub mod files;
pub mod models;
pub mod netlist;
pub mod parts;
pub mod schematic;
pub mod subcircuit;
pub mod units;

pub use chips::{
    ChipCircuit, ChipElement, bridge_circuit, connector_circuit, lm317_circuit, lm386_circuit,
    lm7805_circuit, opamp_circuit, regulator_circuit, scr_circuit, tl431_circuit, triac_circuit,
    uln2003_circuit,
};
pub use models::{DeviceModel, ModelKind, ModelLibrary, OPTO_BETA, opto_models};
pub use netlist::{
    Diagnostic, Element, Netlist, NetlistBuilder, Node, NodeId, Severity, build_netlist,
};
pub use schematic::{
    ANTENNA_CAPACITANCE, ANTENNA_LEAK, ANTENNA_RESISTANCE, BUZZER_CURRENT, Bus, BusId,
    CD4066_DEFAULT_R_ON, CD4066_PINS, CD4066_R_ON, CD4066_SWITCHES, Chip, CommonPin, Component,
    ComponentId, ComponentKind, ConnectorForm, DEFAULT_LOGIC_DELAY, DEFAULT_MCU_CLOCK, DIP_WAYS,
    EARPHONE_CAPACITANCE, EARPHONE_LEAK, FUSE_BLOW_TIME, FUSE_COOL_TIME, FUSE_R_BLOWN, FuseHeat,
    GateOp, Group, GroupId, HC4051_DEFAULT_R_ON, HC4051_PINS, LDR_LUX_RANGE, LDR_R10, LabelId,
    LedColor, LogicIc, MAX_CELSIUS, MAX_FREQUENCY, MAX_STATIONS, MAX7219_DEFAULT_CURRENT,
    MICROPHONE_CURRENT, MIN_CELSIUS, MOST_HEADER_PINS, NetLabel, OPAMP_PARTS, PinDomain, Plug,
    Point, Polarity, RELAY_COIL_LOSS_RATIO, RELAY_COILS, RELAY_R_OFF, RELAY_R_ON, RegulatorPart,
    RelayForm, Rotation, SOURCE_PREFIX, SPEAKER_COIL, SPEAKER_IMPEDANCES, STATIONS, Schematic,
    SourceFile, SourceLanguage, Station, SwitchForm, Waveform, Winding, Wire, WireId,
    ldr_resistance, relay_coil_resistances, source_language_of, thermistor_resistance,
};
