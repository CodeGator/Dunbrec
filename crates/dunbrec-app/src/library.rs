//! The parts palette: default component values and the generic device
//! models placed alongside semiconductor parts.
//!
//! The generic models are deliberately *not* named after real part numbers.
//! Real parts (2N3904, 1N4148, ...) come from a model library checked against
//! manufacturer data.
//!
//! Palette groups say what a part *is* (Diodes, Transistors, ...), never where
//! its model came from or what circuit it is for: a real part sits in its
//! function's group, after the generic one, and is recognisable by its part
//! number. Other names for a part, and other places someone might look for it,
//! are search words (`search_words`).
//!
//! The junction is not listed: it is among the tools above the parts.

use dunbrec_core::{
    ComponentKind, ConnectorForm, DEFAULT_LOGIC_DELAY, DeviceModel, EARPHONE_CAPACITANCE, GateOp,
    LogicIc, ModelKind, Plug, Polarity, RegulatorPart, RelayForm, Schematic, SwitchForm, Waveform,
};

pub(crate) struct PaletteEntry {
    pub name: &'static str,
    pub group: &'static str,
    pub make: fn() -> ComponentKind,
}

/// Contact resistance of a closed and of an open switch (Ω).
pub(crate) const SWITCH_R_ON: f64 = 0.01;
pub(crate) const SWITCH_R_OFF: f64 = 1e9;

pub(crate) const GENERIC_DIODE: &str = "DGEN";
pub(crate) const GENERIC_ZENER: &str = "ZGEN5V1";
pub(crate) const GENERIC_NPN: &str = "QNGEN";
pub(crate) const GENERIC_PNP: &str = "QPGEN";
pub(crate) const GENERIC_NMOS: &str = "MNGEN";
pub(crate) const GENERIC_PMOS: &str = "MPGEN";
pub(crate) const GENERIC_NJF: &str = "JNGEN";
pub(crate) const GENERIC_PJF: &str = "JPGEN";

pub(crate) fn palette() -> &'static [PaletteEntry] {
    const P: &[PaletteEntry] = &[
        PaletteEntry {
            name: "Ground",
            group: "Sources and ground",
            make: || ComponentKind::Ground,
        },
        PaletteEntry {
            name: "Voltage source",
            group: "Sources and ground",
            make: || ComponentKind::VoltageSource {
                waveform: Waveform::Dc(5.0),
            },
        },
        PaletteEntry {
            name: "Sine source",
            group: "Sources and ground",
            make: || ComponentKind::VoltageSource {
                waveform: Waveform::Sine {
                    offset: 0.0,
                    amplitude: 1.0,
                    frequency: 1e3,
                    delay: 0.0,
                    damping: 0.0,
                    phase: 0.0,
                },
            },
        },
        PaletteEntry {
            name: "Pulse source",
            group: "Sources and ground",
            make: || ComponentKind::VoltageSource {
                waveform: Waveform::Pulse {
                    v1: 0.0,
                    v2: 5.0,
                    delay: 0.0,
                    rise: 1e-6,
                    fall: 1e-6,
                    width: 0.5e-3,
                    period: 1e-3,
                },
            },
        },
        PaletteEntry {
            name: "Current source",
            group: "Sources and ground",
            make: || ComponentKind::CurrentSource {
                waveform: Waveform::Dc(1e-3),
            },
        },
        PaletteEntry {
            name: "Antenna",
            group: "Sources and ground",
            make: ComponentKind::antenna,
        },
        PaletteEntry {
            name: "Resistor",
            group: "Passive",
            make: || ComponentKind::Resistor { resistance: 1e3 },
        },
        PaletteEntry {
            name: "Potentiometer",
            group: "Passive",
            make: || ComponentKind::Potentiometer {
                resistance: 10e3,
                wiper: 0.5,
            },
        },
        PaletteEntry {
            name: "Capacitor",
            group: "Passive",
            make: || ComponentKind::Capacitor {
                capacitance: 1e-6,
                initial_voltage: None,
            },
        },
        PaletteEntry {
            name: "Electrolytic capacitor",
            group: "Passive",
            make: || ComponentKind::Electrolytic {
                capacitance: 100e-6,
                rating: 25.0,
                initial_voltage: None,
            },
        },
        PaletteEntry {
            name: "Light-dependent resistor",
            group: "Passive",
            make: || ComponentKind::Ldr { lux: 100.0 },
        },
        PaletteEntry {
            name: "NTC thermistor (10 kΩ)",
            group: "Passive",
            make: || ComponentKind::Thermistor {
                r25: 10e3,
                beta: 3950.0,
            },
        },
        PaletteEntry {
            name: "Fuse (1 A)",
            group: "Passive",
            make: || ComponentKind::Fuse {
                rating: 1.0,
                r_on: 0.05,
            },
        },
        PaletteEntry {
            name: "Lamp (6 V)",
            group: "Passive",
            make: || ComponentKind::Lamp {
                voltage: 6.0,
                current: 0.2,
            },
        },
        PaletteEntry {
            name: "DC motor",
            group: "Passive",
            make: || ComponentKind::DcMotor {
                resistance: 10.0,
                inductance: 2e-3,
            },
        },
        PaletteEntry {
            name: "Variable capacitor",
            group: "Passive",
            make: ComponentKind::variable_capacitor,
        },
        PaletteEntry {
            name: "Inductor",
            group: "Passive",
            make: || ComponentKind::Inductor {
                inductance: 1e-3,
                initial_current: None,
                resistance: 0.0,
            },
        },
        PaletteEntry {
            name: "Transformer",
            group: "Passive",
            make: || ComponentKind::transformer(false),
        },
        PaletteEntry {
            name: "Centre-tapped transformer",
            group: "Passive",
            make: || ComponentKind::transformer(true),
        },
        PaletteEntry {
            name: "Switch",
            group: "Switches and relays",
            make: || ComponentKind::Switch {
                closed: false,
                r_on: SWITCH_R_ON,
                r_off: SWITCH_R_OFF,
                momentary: false,
            },
        },
        PaletteEntry {
            name: "SPDT switch",
            group: "Switches and relays",
            make: || ComponentKind::MultiSwitch {
                form: SwitchForm::Spdt,
                thrown: false,
                r_on: SWITCH_R_ON,
                r_off: SWITCH_R_OFF,
            },
        },
        PaletteEntry {
            name: "DPST switch",
            group: "Switches and relays",
            make: || ComponentKind::MultiSwitch {
                form: SwitchForm::Dpst,
                thrown: false,
                r_on: SWITCH_R_ON,
                r_off: SWITCH_R_OFF,
            },
        },
        PaletteEntry {
            name: "DPDT switch",
            group: "Switches and relays",
            make: || ComponentKind::MultiSwitch {
                form: SwitchForm::Dpdt,
                thrown: false,
                r_on: SWITCH_R_ON,
                r_off: SWITCH_R_OFF,
            },
        },
        PaletteEntry {
            name: "Push button (normally open)",
            group: "Switches and relays",
            make: || ComponentKind::Switch {
                closed: false,
                r_on: SWITCH_R_ON,
                r_off: SWITCH_R_OFF,
                momentary: true,
            },
        },
        PaletteEntry {
            name: "Push button (normally closed)",
            group: "Switches and relays",
            make: || ComponentKind::Switch {
                closed: true,
                r_on: SWITCH_R_ON,
                r_off: SWITCH_R_OFF,
                momentary: true,
            },
        },
        PaletteEntry {
            name: "SPDT relay",
            group: "Switches and relays",
            make: || ComponentKind::relay(RelayForm::Spdt, 5.0),
        },
        PaletteEntry {
            name: "DPDT relay",
            group: "Switches and relays",
            make: || ComponentKind::relay(RelayForm::Dpdt, 5.0),
        },
        PaletteEntry {
            name: "DIP switch, 4-way",
            group: "Switches and relays",
            make: || dip_switch(4),
        },
        PaletteEntry {
            name: "DIP switch, 8-way",
            group: "Switches and relays",
            make: || dip_switch(8),
        },
        PaletteEntry {
            name: "CD4066 analog switch",
            group: "Switches and relays",
            make: || ComponentKind::Cd4066 {
                r_on: dunbrec_core::CD4066_DEFAULT_R_ON,
            },
        },
        PaletteEntry {
            name: "74HC4051 multiplexer",
            group: "Switches and relays",
            make: || ComponentKind::Hc4051 {
                r_on: dunbrec_core::HC4051_DEFAULT_R_ON,
            },
        },
        PaletteEntry {
            name: "Diode",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: GENERIC_DIODE.into(),
            },
        },
        PaletteEntry {
            name: "Zener diode",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: GENERIC_ZENER.into(),
            },
        },
        PaletteEntry {
            name: "1N4148 diode",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N4148".into(),
            },
        },
        PaletteEntry {
            name: "1N914 diode",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N914".into(),
            },
        },
        PaletteEntry {
            name: "1N34A germanium diode",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N34A".into(),
            },
        },
        PaletteEntry {
            name: "1N750 4.7 V zener",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N750".into(),
            },
        },
        PaletteEntry {
            name: "1N4001 rectifier",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N4001".into(),
            },
        },
        PaletteEntry {
            name: "1N4007 rectifier",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N4007".into(),
            },
        },
        PaletteEntry {
            name: "1N5819 Schottky diode",
            group: "Diodes",
            make: || ComponentKind::Diode {
                model: "1N5819".into(),
            },
        },
        PaletteEntry {
            name: "SCR (thyristor)",
            group: "Diodes",
            make: || ComponentKind::Scr,
        },
        PaletteEntry {
            name: "Triac",
            group: "Diodes",
            make: || ComponentKind::Triac,
        },
        PaletteEntry {
            name: "Bridge rectifier",
            group: "Diodes",
            make: || ComponentKind::BridgeRectifier,
        },
        PaletteEntry {
            name: "NPN transistor",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::N,
                model: GENERIC_NPN.into(),
            },
        },
        PaletteEntry {
            name: "PNP transistor",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::P,
                model: GENERIC_PNP.into(),
            },
        },
        PaletteEntry {
            name: "N-MOSFET",
            group: "Transistors",
            make: || ComponentKind::Mosfet {
                polarity: Polarity::N,
                model: GENERIC_NMOS.into(),
            },
        },
        PaletteEntry {
            name: "P-MOSFET",
            group: "Transistors",
            make: || ComponentKind::Mosfet {
                polarity: Polarity::P,
                model: GENERIC_PMOS.into(),
            },
        },
        PaletteEntry {
            name: "N-JFET",
            group: "Transistors",
            make: || ComponentKind::Jfet {
                polarity: Polarity::N,
                model: GENERIC_NJF.into(),
            },
        },
        PaletteEntry {
            name: "P-JFET",
            group: "Transistors",
            make: || ComponentKind::Jfet {
                polarity: Polarity::P,
                model: GENERIC_PJF.into(),
            },
        },
        PaletteEntry {
            name: "2N5457 N-JFET",
            group: "Transistors",
            make: || ComponentKind::Jfet {
                polarity: Polarity::N,
                model: "2N5457".into(),
            },
        },
        PaletteEntry {
            name: "2N5460 P-JFET",
            group: "Transistors",
            make: || ComponentKind::Jfet {
                polarity: Polarity::P,
                model: "2N5460".into(),
            },
        },
        PaletteEntry {
            name: "J111 N-JFET switch",
            group: "Transistors",
            make: || ComponentKind::Jfet {
                polarity: Polarity::N,
                model: "J111".into(),
            },
        },
        PaletteEntry {
            name: "2N3904 NPN",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::N,
                model: "2N3904".into(),
            },
        },
        PaletteEntry {
            name: "2N3906 PNP",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::P,
                model: "2N3906".into(),
            },
        },
        PaletteEntry {
            name: "BC547B NPN",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::N,
                model: "BC547B".into(),
            },
        },
        PaletteEntry {
            name: "BC557B PNP",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::P,
                model: "BC557B".into(),
            },
        },
        PaletteEntry {
            name: "TIP120 power Darlington",
            group: "Transistors",
            make: || ComponentKind::Bjt {
                polarity: Polarity::N,
                model: "TIP120".into(),
            },
        },
        PaletteEntry {
            name: "2N7000 N-MOSFET",
            group: "Transistors",
            make: || ComponentKind::Mosfet {
                polarity: Polarity::N,
                model: "2N7000".into(),
            },
        },
        PaletteEntry {
            name: "IRF540N power MOSFET",
            group: "Transistors",
            make: || ComponentKind::Mosfet {
                polarity: Polarity::N,
                model: "IRF540N".into(),
            },
        },
        PaletteEntry {
            name: "ULN2003 Darlington array",
            group: "Transistors",
            make: || ComponentKind::Uln2003,
        },
        PaletteEntry {
            name: "Opto-coupler",
            group: "Transistors",
            make: || ComponentKind::OptoCoupler { ratio: 1.0 },
        },
        PaletteEntry {
            name: "LED",
            group: "LEDs and displays",
            make: || ComponentKind::Led {
                colour: dunbrec_core::LedColour::Red,
            },
        },
        PaletteEntry {
            name: "RGB LED, common cathode",
            group: "LEDs and displays",
            make: || ComponentKind::RgbLed {
                common: dunbrec_core::CommonPin::Cathode,
            },
        },
        PaletteEntry {
            name: "RGB LED, common anode",
            group: "LEDs and displays",
            make: || ComponentKind::RgbLed {
                common: dunbrec_core::CommonPin::Anode,
            },
        },
        PaletteEntry {
            name: "10-segment LED bar",
            group: "LEDs and displays",
            make: || ComponentKind::LedBar {
                colour: dunbrec_core::LedColour::Red,
            },
        },
        PaletteEntry {
            name: "7-segment, common cathode",
            group: "LEDs and displays",
            make: || ComponentKind::SevenSegment {
                colour: dunbrec_core::LedColour::Red,
                common: dunbrec_core::CommonPin::Cathode,
            },
        },
        PaletteEntry {
            name: "7-segment, common anode",
            group: "LEDs and displays",
            make: || ComponentKind::SevenSegment {
                colour: dunbrec_core::LedColour::Red,
                common: dunbrec_core::CommonPin::Anode,
            },
        },
        PaletteEntry {
            name: "4-digit, common cathode",
            group: "LEDs and displays",
            make: || ComponentKind::FourDigit {
                colour: dunbrec_core::LedColour::Red,
                common: dunbrec_core::CommonPin::Cathode,
            },
        },
        PaletteEntry {
            name: "4-digit, common anode",
            group: "LEDs and displays",
            make: || ComponentKind::FourDigit {
                colour: dunbrec_core::LedColour::Red,
                common: dunbrec_core::CommonPin::Anode,
            },
        },
        PaletteEntry {
            name: "MAX7219 display driver",
            group: "LEDs and displays",
            make: || ComponentKind::Max7219 {
                segment_current: dunbrec_core::MAX7219_DEFAULT_CURRENT,
            },
        },
        PaletteEntry {
            name: "Speaker",
            group: "Sound",
            make: || ComponentKind::Speaker { impedance: 8.0 },
        },
        PaletteEntry {
            name: "Buzzer (5 V)",
            group: "Sound",
            make: || ComponentKind::Buzzer { voltage: 5.0 },
        },
        PaletteEntry {
            name: "Microphone (electret)",
            group: "Sound",
            make: || ComponentKind::Microphone {
                amplitude: 10e-6,
                frequency: 1e3,
            },
        },
        PaletteEntry {
            name: "Crystal earphone",
            group: "Sound",
            make: || ComponentKind::Earphone {
                capacitance: EARPHONE_CAPACITANCE,
            },
        },
        PaletteEntry {
            name: "741 op-amp",
            group: "Amplifiers",
            make: || ComponentKind::OpAmp {
                part: "uA741".into(),
            },
        },
        PaletteEntry {
            name: "LM358 op-amp",
            group: "Amplifiers",
            make: || ComponentKind::OpAmp {
                part: "LM358".into(),
            },
        },
        PaletteEntry {
            name: "TL072 op-amp",
            group: "Amplifiers",
            make: || ComponentKind::OpAmp {
                part: "TL072".into(),
            },
        },
        PaletteEntry {
            name: "NE5532 op-amp",
            group: "Amplifiers",
            make: || ComponentKind::OpAmp {
                part: "NE5532".into(),
            },
        },
        PaletteEntry {
            name: "LM386 audio amplifier",
            group: "Amplifiers",
            make: || ComponentKind::Lm386,
        },
        PaletteEntry {
            name: "LM393 comparator",
            group: "Comparators",
            make: || ComponentKind::Lm393,
        },
        PaletteEntry {
            name: "7805 regulator (5 V)",
            group: "Voltage regulators",
            make: || ComponentKind::Lm7805,
        },
        PaletteEntry {
            name: "TL431 shunt regulator",
            group: "Voltage regulators",
            make: || ComponentKind::Tl431,
        },
        PaletteEntry {
            name: "LM317 adjustable regulator",
            group: "Voltage regulators",
            make: || ComponentKind::Lm317,
        },
        PaletteEntry {
            name: "LM1117 regulator (3.3 V, low dropout)",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm1117x33,
            },
        },
        PaletteEntry {
            name: "7812 regulator (12 V)",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm7812,
            },
        },
        PaletteEntry {
            name: "7815 regulator (15 V)",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm7815,
            },
        },
        PaletteEntry {
            name: "7905 regulator (-5 V)",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm7905,
            },
        },
        PaletteEntry {
            name: "7912 regulator (-12 V)",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm7912,
            },
        },
        PaletteEntry {
            name: "7915 regulator (-15 V)",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm7915,
            },
        },
        PaletteEntry {
            name: "LM337 negative adjustable regulator",
            group: "Voltage regulators",
            make: || ComponentKind::Regulator {
                part: RegulatorPart::Lm337,
            },
        },
        PaletteEntry {
            name: "NE555 timer",
            group: "Timers and clocks",
            make: || ComponentKind::Timer555,
        },
        PaletteEntry {
            name: "TLC555 timer (CMOS)",
            group: "Timers and clocks",
            make: || ComponentKind::Tlc555,
        },
        PaletteEntry {
            name: "Clock",
            group: "Timers and clocks",
            make: || ComponentKind::Clock {
                frequency: 1e3,
                duty: 0.5,
            },
        },
        PaletteEntry {
            name: "AND gate",
            group: "Digital",
            make: || ComponentKind::Gate {
                op: GateOp::And,
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "OR gate",
            group: "Digital",
            make: || ComponentKind::Gate {
                op: GateOp::Or,
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "NAND gate",
            group: "Digital",
            make: || ComponentKind::Gate {
                op: GateOp::Nand,
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "NOR gate",
            group: "Digital",
            make: || ComponentKind::Gate {
                op: GateOp::Nor,
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "XOR gate",
            group: "Digital",
            make: || ComponentKind::Gate {
                op: GateOp::Xor,
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "XNOR gate",
            group: "Digital",
            make: || ComponentKind::Gate {
                op: GateOp::Xnor,
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "Inverter (NOT)",
            group: "Digital",
            make: || ComponentKind::Inverter {
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "D flip-flop",
            group: "Digital",
            make: || ComponentKind::DFlipFlop {
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "4-bit counter",
            group: "Digital",
            make: || ComponentKind::Counter4 {
                delay: DEFAULT_LOGIC_DELAY,
            },
        },
        PaletteEntry {
            name: "74HC595 shift register",
            group: "Digital",
            make: || ComponentKind::Hc595,
        },
        PaletteEntry {
            name: "74HC165 shift register (parallel in)",
            group: "Digital",
            make: || ComponentKind::LogicIc {
                part: LogicIc::Hc165,
            },
        },
        PaletteEntry {
            name: "74HC138 decoder (3 to 8)",
            group: "Digital",
            make: || ComponentKind::LogicIc {
                part: LogicIc::Hc138,
            },
        },
        PaletteEntry {
            name: "CD4511 seven-segment decoder",
            group: "Digital",
            make: || ComponentKind::LogicIc {
                part: LogicIc::Cd4511,
            },
        },
        PaletteEntry {
            name: "74HC151 multiplexer (8 to 1)",
            group: "Digital",
            make: || ComponentKind::LogicIc {
                part: LogicIc::Hc151,
            },
        },
        PaletteEntry {
            name: "74HC157 multiplexer (quad 2 to 1)",
            group: "Digital",
            make: || ComponentKind::LogicIc {
                part: LogicIc::Hc157,
            },
        },
        PaletteEntry {
            name: "74HC14 Schmitt inverters (hex)",
            group: "Digital",
            make: || ComponentKind::LogicIc {
                part: LogicIc::Hc14,
            },
        },
        PaletteEntry {
            name: "Logic switch",
            group: "Digital",
            make: || ComponentKind::LogicSwitch { high: false },
        },
        PaletteEntry {
            name: "Logic LED",
            group: "Digital",
            make: || ComponentKind::LogicLed,
        },
        PaletteEntry {
            name: "ATmega328P (Arduino)",
            group: "Microcontrollers",
            make: || ComponentKind::Mcu {
                // No program until the user chooses a demo or a file.
                firmware: String::new(),
                clock: dunbrec_core::DEFAULT_MCU_CLOCK,
                chip: dunbrec_core::Chip::Atmega328p,
            },
        },
        PaletteEntry {
            name: "ATmega168 (Arduino)",
            group: "Microcontrollers",
            make: || ComponentKind::Mcu {
                firmware: String::new(),
                clock: dunbrec_core::DEFAULT_MCU_CLOCK,
                chip: dunbrec_core::Chip::Atmega168,
            },
        },
        PaletteEntry {
            name: "Battery",
            group: "Connectors",
            make: || ComponentKind::Connector {
                form: ConnectorForm::Battery,
                plug: crate::connectors::NINE_VOLT,
            },
        },
        PaletteEntry {
            name: "DC barrel jack",
            group: "Connectors",
            make: || ComponentKind::Connector {
                form: ConnectorForm::BarrelJack,
                plug: crate::connectors::ADAPTER_9V,
            },
        },
        PaletteEntry {
            name: "USB power socket",
            group: "Connectors",
            make: || ComponentKind::Connector {
                form: ConnectorForm::UsbPower,
                plug: crate::connectors::CHARGER,
            },
        },
        PaletteEntry {
            name: "Screw terminal, 2-way",
            group: "Connectors",
            make: || ComponentKind::Connector {
                form: ConnectorForm::Terminal2,
                plug: Plug::Nothing,
            },
        },
        PaletteEntry {
            name: "Screw terminal, 3-way",
            group: "Connectors",
            make: || ComponentKind::Connector {
                form: ConnectorForm::Terminal3,
                plug: Plug::Nothing,
            },
        },
        PaletteEntry {
            name: "Pin header",
            group: "Connectors",
            make: || ComponentKind::Connector {
                form: ConnectorForm::Header { pins: 8 },
                plug: Plug::Nothing,
            },
        },
        PaletteEntry {
            name: "VCVS (E)",
            group: "Controlled sources",
            make: || ComponentKind::Vcvs { gain: 10.0 },
        },
        PaletteEntry {
            name: "VCCS (G)",
            group: "Controlled sources",
            make: || ComponentKind::Vccs {
                transconductance: 1e-3,
            },
        },
        PaletteEntry {
            name: "CCVS (H)",
            group: "Controlled sources",
            make: || ComponentKind::Ccvs {
                transresistance: 1e3,
            },
        },
        PaletteEntry {
            name: "CCCS (F)",
            group: "Controlled sources",
            make: || ComponentKind::Cccs { gain: 10.0 },
        },
    ];
    P
}

/// A DIP switch of `ways` switches, all open.
fn dip_switch(ways: u8) -> ComponentKind {
    ComponentKind::DipSwitch {
        ways,
        closed: 0,
        r_on: SWITCH_R_ON,
        r_off: SWITCH_R_OFF,
    }
}

/// Words a part is also found by: other names for it, and the uses someone
/// might look for it under.
fn search_words(kind: &ComponentKind) -> &'static str {
    use ComponentKind as K;
    match kind {
        K::Ground => "gnd earth",
        K::Junction | K::Resistor { .. } | K::Capacitor { .. } => "",
        K::Potentiometer { .. } => "variable resistor volume",
        K::VariableCapacitor { .. } => "radio tuning",
        K::Inductor { .. } => "coil choke",
        K::Transformer { .. } => "coil winding",
        K::Antenna { .. } => "radio aerial",
        K::VoltageSource { waveform } => match waveform {
            Waveform::Dc(_) => "battery power supply dc",
            Waveform::Sine { .. } => "signal generator ac",
            Waveform::Pulse { .. } => "signal generator square wave",
            _ => "",
        },
        K::CurrentSource { .. } => "",
        K::Diode { model } if model == "1N34A" => "radio detector",
        K::Diode { .. } => "",
        K::Scr => "thyristor silicon controlled rectifier latch dimmer",
        K::Triac => "thyristor triac ac switch dimmer mains",
        K::BridgeRectifier => "diode rectifier full wave ac dc db107 kbpc w04",
        K::Subcircuit(_) => "spice subckt custom user part chip ic",
        K::Tl431 => "tl431 reference zener shunt regulator voltage reference adjustable",
        K::Bjt { .. } => "bjt",
        K::Mosfet { .. } => "transistor fet",
        K::Jfet { .. } => "transistor fet jfet junction depletion pinch off",
        K::Switch { momentary, .. } => {
            if *momentary {
                "switch button"
            } else {
                ""
            }
        }
        K::MultiSwitch { .. } => "",
        K::DipSwitch { .. } => "dip switch bank dipswitch configuration",
        K::Relay { .. } => "switch coil",
        K::OptoCoupler { .. } => "optocoupler optoisolator isolator pc817",
        K::Led { .. } => "light emitting diode",
        K::LedBar { .. } | K::SevenSegment { .. } | K::FourDigit { .. } => "led light digit number",
        K::RgbLed { .. } => "led light colour multicolour tricolour rgb",
        K::Speaker { .. } => "audio",
        K::Microphone { .. } => "audio mic",
        K::Earphone { .. } => "radio audio headphone",
        K::OpAmp { .. } => "opamp chip ic",
        K::Lm386 | K::Cd4066 { .. } => "chip ic",
        K::Hc4051 { .. } => "4051 multiplexer demultiplexer mux analog switch chip ic",
        K::Uln2003 => "darlington driver motor stepper coil chip ic",
        K::Max7219 { .. } => "led display driver digit matrix multiplex spi chip ic",
        K::Hc595 => "595 shift register output expander shiftout chip ic",
        K::LogicIc { part } => match part {
            LogicIc::Hc165 => "165 shift register input expander shiftin parallel serial chip ic",
            LogicIc::Hc138 => "138 decoder demultiplexer address select chip ic",
            LogicIc::Cd4511 => "4511 bcd seven segment display decoder driver latch chip ic",
            LogicIc::Hc151 => "151 multiplexer mux data selector chip ic",
            LogicIc::Hc157 => "157 multiplexer mux data selector chip ic",
            LogicIc::Hc14 => "14 inverter not schmitt trigger hex chip ic",
        },
        K::Lm7805 | K::Lm317 | K::Regulator { .. } => "power supply chip ic",
        K::Electrolytic { .. } => "polarised polarized",
        K::Lamp { .. } => "bulb light filament incandescent",
        K::Buzzer { .. } => "piezo beeper alarm",
        K::DcMotor { .. } => "motor fan actuator",
        K::Ldr { .. } => "ldr photoresistor photocell light sensor",
        K::Fuse { .. } => "fuse circuit breaker overcurrent protection blow",
        K::Thermistor { .. } => "ntc ptc temperature sensor thermometer",
        K::Connector { form, .. } => crate::connectors::search_words(*form),
        K::Timer555 => "ne555 oscillator chip ic",
        K::Tlc555 => "lmc555 icm7555 7555 oscillator chip ic",
        K::Lm393 => "lm2903 chip ic",
        K::Clock { .. } => "oscillator square wave",
        K::Gate { .. } | K::Inverter { .. } | K::DFlipFlop { .. } | K::Counter4 { .. } => {
            "logic chip ic"
        }
        K::LogicSwitch { .. } => "",
        K::LogicLed => "light",
        K::Mcu { .. } => "mcu avr chip ic",
        K::Vcvs { .. } | K::Vccs { .. } | K::Ccvs { .. } | K::Cccs { .. } => "dependent",
    }
}

/// Whether `query` occurs in `text` at the start of a word, so that "led" does
/// not find "controlled".
fn starts_a_word(text: &str, query: &str) -> bool {
    text.to_lowercase().match_indices(query).any(|(at, _)| {
        let before = text.to_lowercase()[..at].chars().next_back();
        !before.is_some_and(char::is_alphanumeric)
    })
}

/// Palette entries grouped for display: groups in order of first appearance,
/// entries in list order within each. `query` (lower case; empty matches
/// everything) is words and quantities (`part_search`): each word must occur in
/// the entry's name, or start a word of its part type ("operational
/// amplifier") or search words ("coil"), so typing "diode" lists every diode and
/// "3904" finds one part; each quantity ("5V", "1A") must fit what is known of
/// the part, and the closest fits come first. If no part matches by itself, a
/// group's name finds all its parts ("sound"). Groups with no matching entry
/// are left out.
pub(crate) fn palette_groups(query: &str) -> Vec<(&'static str, Vec<&'static PaletteEntry>)> {
    let query = crate::part_search::Query::parse(query);
    let word_matches = |entry: &PaletteEntry, word: &str| {
        let kind = (entry.make)();
        let facts = crate::part_search::facts_of(entry.name);
        entry.name.to_lowercase().contains(word)
            || starts_a_word(crate::properties::kind_name(&kind), word)
            || starts_a_word(search_words(&kind), word)
            || facts.is_some_and(|f| starts_a_word(f.words(), word))
    };
    // How far each matching entry is from what was asked; none for a miss.
    let fit = |entry: &PaletteEntry| -> Option<f64> {
        if !query.words.iter().all(|w| word_matches(entry, w)) {
            return None;
        }
        if query.asks.is_empty() {
            return Some(0.0);
        }
        crate::part_search::facts_of(entry.name)?.misfit_of(&query.asks)
    };
    let mut scored: Vec<(f64, &PaletteEntry)> = palette()
        .iter()
        .filter_map(|e| fit(e).map(|s| (s, e)))
        .collect();
    // A stable sort: parts that fit equally stay in list order.
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut found: Vec<&PaletteEntry> = scored.into_iter().map(|(_, e)| e).collect();
    if found.is_empty() && query.asks.is_empty() && !query.is_empty() {
        found = palette()
            .iter()
            .filter(|e| query.words.iter().all(|w| starts_a_word(e.group, w)))
            .collect();
    }
    let mut groups: Vec<(&'static str, Vec<&'static PaletteEntry>)> = Vec::new();
    for entry in found {
        match groups.iter_mut().find(|(g, _)| *g == entry.group) {
            Some((_, entries)) => entries.push(entry),
            None => groups.push((entry.group, vec![entry])),
        }
    }
    groups
}

/// The generic model a palette part refers to, if it is not yet in the
/// schematic's library.
fn generic_model(name: &str) -> Option<DeviceModel> {
    let m = match name {
        GENERIC_DIODE => DeviceModel::new(name, ModelKind::Diode)
            .with("IS", 1e-14)
            .with("RS", 1.0)
            .with("CJO", 2e-12)
            .with("TT", 5e-9),
        GENERIC_ZENER => DeviceModel::new(name, ModelKind::Diode)
            .with("IS", 1e-14)
            .with("RS", 1.0)
            .with("BV", 5.1)
            .with("IBV", 1e-3)
            .with("CJO", 50e-12),
        GENERIC_NPN | GENERIC_PNP => {
            let kind = if name == GENERIC_NPN {
                ModelKind::Npn
            } else {
                ModelKind::Pnp
            };
            DeviceModel::new(name, kind)
                .with("IS", 1e-14)
                .with("BF", 200.0)
                .with("VAF", 100.0)
                .with("CJE", 8e-12)
                .with("CJC", 4e-12)
                .with("TF", 0.4e-9)
        }
        GENERIC_NMOS => DeviceModel::new(name, ModelKind::Nmos)
            .with("VTO", 2.0)
            .with("KP", 0.1)
            .with("LAMBDA", 0.01)
            .with("CGSO", 50e-12)
            .with("CGDO", 10e-12)
            .with("CBD", 20e-12),
        GENERIC_PMOS => DeviceModel::new(name, ModelKind::Pmos)
            .with("VTO", -2.0)
            .with("KP", 0.05)
            .with("LAMBDA", 0.01)
            .with("CGSO", 50e-12)
            .with("CGDO", 10e-12)
            .with("CBD", 20e-12),
        GENERIC_NJF | GENERIC_PJF => {
            // As in SPICE, VTO is negative for both: the voltages of a P-channel
            // part are turned round before it is compared with it.
            let kind = if name == GENERIC_NJF {
                ModelKind::Njf
            } else {
                ModelKind::Pjf
            };
            DeviceModel::new(name, kind)
                .with("VTO", -2.0)
                .with("BETA", 1e-3)
                .with("LAMBDA", 0.01)
                .with("CGS", 4e-12)
                .with("CGD", 3e-12)
        }
        _ => return None,
    };
    Some(m)
}

/// Make sure the model a component refers to exists, adding the generic
/// model if it is one of ours and missing.
/// Make sure the model a component refers to exists, adding it from the
/// generic models or the library of real parts if it is missing.
pub(crate) fn ensure_model(schematic: &mut Schematic, kind: &ComponentKind) {
    if let Some(name) = kind.model_name()
        && schematic.models.get(name).is_none()
        && let Some(model) =
            generic_model(name).or_else(|| dunbrec_core::parts::standard_model(name))
    {
        schematic.models.insert(model);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::{Point, build_netlist};

    fn names(groups: &[(&str, Vec<&PaletteEntry>)]) -> Vec<&'static str> {
        groups
            .iter()
            .flat_map(|(_, entries)| entries.iter().map(|e| e.name))
            .collect()
    }

    #[test]
    fn groups_describe_what_a_part_is() {
        let all = palette_groups("");
        // Every entry appears exactly once, and none sits in a provenance group.
        let listed = names(&all);
        assert_eq!(listed.len(), palette().len());
        assert!(all.iter().all(|(g, _)| *g != "Real parts"));
        let group_of = |part: &str| {
            all.iter()
                .find(|(_, entries)| entries.iter().any(|e| e.name == part))
                .map(|(g, _)| *g)
        };
        // A real part sits with its generic siblings, after them.
        assert_eq!(group_of("2N3904 NPN"), Some("Transistors"));
        assert_eq!(group_of("NPN transistor"), Some("Transistors"));
        assert_eq!(group_of("1N4148 diode"), group_of("Diode"));
        let transistors = &all.iter().find(|(g, _)| *g == "Transistors").unwrap().1;
        let position = |n: &str| transistors.iter().position(|e| e.name == n).unwrap();
        assert!(position("NPN transistor") < position("2N3904 NPN"));
    }

    #[test]
    fn groups_are_listed_most_used_first() {
        let groups: Vec<_> = palette_groups("").iter().map(|(g, _)| *g).collect();
        assert_eq!(
            groups,
            [
                "Sources and ground",
                "Passive",
                "Switches and relays",
                "Diodes",
                "Transistors",
                "LEDs and displays",
                "Sound",
                "Amplifiers",
                "Comparators",
                "Voltage regulators",
                "Timers and clocks",
                "Digital",
                "Microcontrollers",
                "Connectors",
                "Controlled sources"
            ]
        );
        assert_eq!(palette()[0].name, "Ground");
    }

    #[test]
    fn parts_sit_with_what_they_are() {
        let all = palette_groups("");
        let group_of = |part: &str| {
            all.iter()
                .find(|(_, entries)| entries.iter().any(|e| e.name == part))
                .map(|(g, _)| *g)
        };
        for (part, group) in [
            ("Antenna", "Sources and ground"),
            ("Variable capacitor", "Passive"),
            ("Crystal earphone", "Sound"),
            ("CD4066 analog switch", "Switches and relays"),
            ("741 op-amp", "Amplifiers"),
            ("LM386 audio amplifier", "Amplifiers"),
            ("LM317 adjustable regulator", "Voltage regulators"),
            ("NE555 timer", "Timers and clocks"),
            ("TLC555 timer (CMOS)", "Timers and clocks"),
            ("LM358 op-amp", "Amplifiers"),
            ("LM393 comparator", "Comparators"),
            ("Clock", "Timers and clocks"),
            ("AND gate", "Digital"),
        ] {
            assert_eq!(group_of(part), Some(group), "{part}");
        }
    }

    #[test]
    fn parts_are_found_by_other_names_and_uses() {
        assert_eq!(
            names(&palette_groups("radio")),
            [
                "Antenna",
                "Variable capacitor",
                "1N34A germanium diode",
                "Crystal earphone"
            ]
        );
        for (query, part) in [
            ("battery", "Voltage source"),
            ("gnd", "Ground"),
            ("coil", "Inductor"),
            ("variable resistor", "Potentiometer"),
            ("opamp", "TL072 op-amp"),
            ("chip", "NE555 timer"),
            ("555", "NE555 timer"),
            ("555", "TLC555 timer (CMOS)"),
            ("7555", "TLC555 timer (CMOS)"),
            ("comparator", "LM393 comparator"),
            ("switch", "Push button (normally open)"),
            ("transistor", "N-MOSFET"),
            ("headphone", "Crystal earphone"),
            ("mic", "Microphone (electret)"),
            ("power supply", "7805 regulator (5 V)"),
        ] {
            assert!(names(&palette_groups(query)).contains(&part), "{query}");
        }
    }

    #[test]
    fn a_group_name_finds_its_parts_only_if_no_part_matches() {
        assert_eq!(
            names(&palette_groups("sound")),
            [
                "Speaker",
                "Buzzer (5 V)",
                "Microphone (electret)",
                "Crystal earphone"
            ]
        );
        // "Switches and relays" does not bring every switch with it.
        assert_eq!(
            names(&palette_groups("relay")),
            ["SPDT relay", "DPDT relay"]
        );
        assert_eq!(names(&palette_groups("clock")), ["Clock"]);
    }

    #[test]
    fn leds_are_under_their_group_and_found_by_searching() {
        let found = names(&palette_groups("led"));
        assert!(found.contains(&"LED"));
        assert!(found.contains(&"Logic LED"));
        assert!(found.contains(&"7-segment, common anode"));
        // Not "controlled".
        assert!(!found.contains(&"VCVS (E)"));
        assert_eq!(
            names(&palette_groups("displays")),
            vec![
                "LED",
                "RGB LED, common cathode",
                "RGB LED, common anode",
                "10-segment LED bar",
                "7-segment, common cathode",
                "7-segment, common anode",
                "4-digit, common cathode",
                "4-digit, common anode",
                "MAX7219 display driver"
            ]
        );
    }

    #[test]
    fn switches_and_relays_share_a_group() {
        let all = palette_groups("");
        let switches = &all
            .iter()
            .find(|(g, _)| *g == "Switches and relays")
            .unwrap()
            .1;
        let names: Vec<_> = switches.iter().map(|e| e.name).collect();
        assert_eq!(
            names,
            [
                "Switch",
                "SPDT switch",
                "DPST switch",
                "DPDT switch",
                "Push button (normally open)",
                "Push button (normally closed)",
                "SPDT relay",
                "DPDT relay",
                "DIP switch, 4-way",
                "DIP switch, 8-way",
                "CD4066 analog switch",
                "74HC4051 multiplexer"
            ]
        );
        // Searching by part type finds them.
        assert!(
            super::palette_groups("push")
                .iter()
                .any(|(g, _)| *g == "Switches and relays")
        );
        // The plain switch is not a passive part.
        let passive = &all.iter().find(|(g, _)| *g == "Passive").unwrap().1;
        assert!(passive.iter().all(|e| e.name != "Switch"));
    }

    #[test]
    fn searching_matches_name_group_and_part_type() {
        // By part number.
        assert_eq!(names(&palette_groups("3904")), vec!["2N3904 NPN"]);
        // By group: every diode, generic and real.
        let diodes = names(&palette_groups("diode"));
        for d in ["Diode", "Zener diode", "1N4148 diode", "1N914 diode"] {
            assert!(diodes.contains(&d), "{diodes:?}");
        }
        // By part type, which the name does not contain.
        assert!(names(&palette_groups("operational")).contains(&"741 op-amp"));
        assert!(names(&palette_groups("transistor")).contains(&"2N3906 PNP"));
        // Nothing matches nonsense; groups without matches are left out.
        assert!(palette_groups("zzzz").is_empty());
        assert!(
            palette_groups("3904")
                .iter()
                .all(|(_, entries)| !entries.is_empty())
        );
    }

    #[test]
    fn searching_understands_what_is_asked_for() {
        // A voltage and a current, with a word.
        assert_eq!(
            names(&palette_groups("5V regulator, 1A")),
            ["7805 regulator (5 V)", "LM317 adjustable regulator"]
        );
        // The adjustable parts reach other voltages; the shunt one cannot carry 1 A.
        assert_eq!(
            names(&palette_groups("9 v regulator 1 a")),
            ["LM317 adjustable regulator"]
        );
        assert_eq!(
            names(&palette_groups("12v regulator")),
            [
                "7812 regulator (12 V)",
                "TL431 shunt regulator",
                "LM317 adjustable regulator"
            ]
        );
        // Negative ones are asked for by sign or by word.
        assert_eq!(
            names(&palette_groups("-5v regulator")),
            [
                "7905 regulator (-5 V)",
                "LM337 negative adjustable regulator"
            ]
        );
        assert!(
            names(&palette_groups("negative regulator"))
                .contains(&"LM337 negative adjustable regulator")
        );
        assert!(!names(&palette_groups("negative regulator")).contains(&"7805 regulator (5 V)"));
        // Too much current for any regulator; transistors that can carry it come
        // closest first.
        assert!(names(&palette_groups("regulator 10a")).is_empty());
        let big = names(&palette_groups("transistor 4A"));
        assert_eq!(big.first(), Some(&"TIP120 power Darlington"));
        assert!(big.contains(&"IRF540N power MOSFET"));
        // A part with no figures is not found by one.
        assert!(names(&palette_groups("resistor 5v")).is_empty());
        // Plain words still work, in any order.
        assert_eq!(
            names(&palette_groups("regulator 7805")),
            ["7805 regulator (5 V)"]
        );
    }

    #[test]
    fn every_palette_part_has_its_model() {
        let mut s = Schematic::new();
        for entry in palette() {
            let kind = (entry.make)();
            ensure_model(&mut s, &kind);
            if let Some(name) = kind.model_name() {
                assert!(s.models.get(name).is_some(), "{} lacks {name}", entry.name);
            }
            s.add_component(kind, Point::default());
        }
        let netlist = build_netlist(&s);
        assert!(
            !netlist.diagnostics.iter().any(|d| matches!(
                d,
                dunbrec_core::Diagnostic::MissingModel { .. }
                    | dunbrec_core::Diagnostic::WrongModelKind { .. }
            )),
            "{:?}",
            netlist.diagnostics
        );
    }
}
