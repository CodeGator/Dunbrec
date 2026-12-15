//! Adding and removing parts on the assistant's suggestion.
//!
//! The assistant lists parts with the net each pin joins, in pin order. A
//! part with many pins may instead name just the pins it uses, and a pin of
//! a part already there may stand for its net (`U1.D13`; for a
//! microcontroller's pin the chip's name may be left off when there is only
//! one chip):
//!
//! ````text
//! ```dunbrec-add
//! R5 resistor 10k VOUT 0
//! Q2 npn 2N3904 C1 B1 0
//! R6 resistor 220 U1.D13 LEDA
//! DS1 7seg-cathode red a=SA b=SB COM=0
//! ```
//!
//! ```dunbrec-remove
//! R3
//! ```
//! ````
//!
//! A part with two pins that join nets the circuit already has is drawn next
//! to them with real wires: positions near the pins it must reach are tried
//! in each rotation, wires run at right angles to a pin already on each net
//! (or to an existing ground symbol), and the tidiest drawing that passes the
//! check below is used. Parts in series that lead away from a net the circuit
//! has (a resistor and an LED from a pin to ground, say) are drawn in a row
//! from a pin on it, again with wires. A part of three to eight pins that
//! joins the circuit is placed beside the nets it uses: wires to those, a
//! ground symbol for each grounded pin, and a named stub for a net nothing
//! drawn is on yet. Any other part is laid out in empty
//! space below the drawing. Like an imported netlist, each of its pins gets a short stub
//! ending in a net label (or a ground symbol for net `0`), and same-named
//! labels are connected. A net the circuit never named (`N001`) first gets a
//! label of its own on one of its pins.
//!
//! Either way the netlist is checked afterwards: every new pin must be on the
//! net that was asked for, and no two nets that were separate may have been
//! joined. Otherwise nothing is changed.

use std::collections::{HashMap, HashSet};

use dunbrec_core::units::{format_ratio, format_value, parse_eng, parse_ratio};
use dunbrec_core::{
    CD4066_DEFAULT_R_ON, Chip, CommonPin, ComponentId, ComponentKind as K, ConnectorForm,
    DEFAULT_LOGIC_DELAY, DEFAULT_MCU_CLOCK, EARPHONE_CAPACITANCE, GateOp, HC4051_DEFAULT_R_ON,
    LedColour, LogicIc, MAX7219_DEFAULT_CURRENT, MICROPHONE_CURRENT, MOST_HEADER_PINS, ModelKind,
    ModelLibrary, Netlist, NodeId, OPAMP_PARTS, Plug, Point, Polarity, RegulatorPart, RelayForm,
    Rotation, Schematic, SwitchForm, Waveform, build_netlist,
};
use dunbrec_io::layout::{
    self, MANY_PINS, Part, STUB, UNJOINED, ground_rotation, is_ground, pin_direction,
};
use dunbrec_io::tidy;

use crate::canvas::NodeMap;
use crate::library::{
    self, GENERIC_DIODE, GENERIC_NJF, GENERIC_NMOS, GENERIC_NPN, GENERIC_PJF, GENERIC_PMOS,
    GENERIC_PNP, GENERIC_ZENER, SWITCH_R_OFF, SWITCH_R_ON,
};

mod rewire;
mod rows;
pub(crate) use rewire::{Move, REWIRE_TAG, check_rewire, parse_rewire, rewire};

/// Fence tag of a block that adds parts.
pub(crate) const ADD_TAG: &str = "dunbrec-add";
/// Fence tag of a block that removes parts.
pub(crate) const REMOVE_TAG: &str = "dunbrec-remove";

/// Rows between the bottom of the existing drawing and the new parts.
const GAP: i32 = 12;
/// Rows left clear between it and the top of new parts that reach far up.
const CLEARANCE: i32 = 4;

/// A part to add.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewPart {
    pub designator: String,
    pub kind: K,
    /// The net of each pin, in pin order.
    pub nets: Vec<String>,
    /// "resistor 10 kΩ", for the card.
    pub summary: String,
}

fn skip(line: &str) -> bool {
    line.is_empty() || line.starts_with('#') || line.starts_with("//")
}

/// Read the lines of a `dunbrec-add` block.
pub(crate) fn parse_add(body: &str) -> Result<Vec<NewPart>, String> {
    let mut parts = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if skip(line) {
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() < 4 {
            return Err(format!(
                "“{line}” should read: DESIGNATOR kind value net net …"
            ));
        }
        let designator = words[0];
        if !designator
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || !designator.starts_with(|c: char| c.is_ascii_alphabetic())
        {
            return Err(format!("“{designator}” is not a usable designator."));
        }
        let (kind, summary) = build_kind(&words[1].to_ascii_lowercase(), words[2])
            .map_err(|e| format!("{designator}: {e}"))?;
        let pins = kind.pins();
        let named = may_name_pins(&kind) && words[3..].iter().any(|n| n.contains('='));
        let nets = if named {
            named_nets(designator, &kind, &words[3..])?
        } else {
            words[3..].iter().map(|n| n.to_string()).collect()
        };
        if let Some(bad) = nets.iter().find(|n| n.contains('=')) {
            return Err(format!(
                "{designator}: write the nets in pin order, without “{bad}”."
            ));
        }
        if nets.len() != pins.len() {
            let names: Vec<&str> = pins.iter().map(|p| p.name).collect();
            return Err(format!(
                "{designator}: a {} has {} pins ({}) but {} nets were given.",
                words[1],
                pins.len(),
                names.join(" "),
                nets.len()
            ));
        }
        parts.push(NewPart {
            designator: designator.to_string(),
            kind,
            nets,
            summary,
        });
    }
    if parts.is_empty() {
        return Err("The block has no parts in it.".into());
    }
    Ok(parts)
}

/// Whether a part may be given by naming only the pins it uses: one with
/// many pins, or a relay, which often has a contact spare.
fn may_name_pins(kind: &K) -> bool {
    kind.pins().len() > MANY_PINS || matches!(kind, K::Relay { .. })
}

/// The nets of a part's pins from `PIN=NET` words: pins not named are left
/// unjoined.
fn named_nets(designator: &str, kind: &K, words: &[&str]) -> Result<Vec<String>, String> {
    let pins = kind.pins();
    let mut nets = vec![UNJOINED.to_string(); pins.len()];
    for word in words {
        let Some((name, net)) = word.split_once('=').filter(|(_, net)| !net.is_empty()) else {
            return Err(format!(
                "{designator}: name every pin used as PIN=NET, or none of them (“{word}”)."
            ));
        };
        let at = pins
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| {
                let names: Vec<&str> = pins.iter().map(|p| p.name).collect();
                format!(
                    "{designator} has no pin called {name}; its pins are {}.",
                    names.join(" ")
                )
            })?;
        if nets[at] != UNJOINED {
            return Err(format!("{designator}: pin {name} is given twice."));
        }
        nets[at] = net.to_string();
    }
    Ok(nets)
}

/// Read the lines of a `dunbrec-remove` block: one designator per line.
pub(crate) fn parse_remove(body: &str) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    for raw in body.lines() {
        let line = raw.trim();
        if skip(line) {
            continue;
        }
        if line.split_whitespace().count() != 1 {
            return Err(format!("“{line}”: give one designator per line."));
        }
        names.push(line.to_string());
    }
    if names.is_empty() {
        return Err("The block has no parts in it.".into());
    }
    Ok(names)
}

/// The parts that can be added: the word that names each, a value that is
/// valid for it, and what the value means. The assistant is told this list,
/// with the pin order read from the real part, so the two cannot disagree.
const KINDS: &[(&str, &str, &str)] = &[
    ("resistor", "1k", "ohms"),
    ("capacitor", "100n", "farads"),
    ("inductor", "1m", "henries"),
    ("potentiometer", "10k", "total ohms"),
    ("lamp", "6@0.2", "volts@amps rated, such as 6@0.2"),
    ("buzzer", "5", "its rated volts"),
    ("fuse", "1", "its rating in amps"),
    ("motor", "10@2m", "winding ohms@henries"),
    ("ldr", "100", "the light on it in lux: 0.1 to 100000"),
    (
        "thermistor",
        "10k",
        "ohms at 25 C, or ohms@beta such as 10k@3950",
    ),
    ("speaker", "8", "its impedance in ohms: 4, 8 or 16"),
    (
        "microphone",
        "10u@1k",
        "its sine signal, peak amps@hertz, or default; power it from a supply through a resistor",
    ),
    ("switch", "open", "open or closed"),
    ("transformer", "10:1", TURNS),
    ("transformer-ct", "10:1", TURNS),
    (
        "optocoupler",
        "100",
        "its current transfer ratio in percent, or default",
    ),
    ("relay", "5", COIL),
    ("relay-dpdt", "5", COIL),
    (
        "varcap",
        "365p",
        "a variable capacitor's most capacitance; it starts at the middle",
    ),
    (
        "antenna",
        "default",
        "the word default: medium wave stations at 600, 850 and 1200 kHz",
    ),
    (
        "earphone",
        "default",
        "the word default: a crystal earphone",
    ),
    ("vsource", "5", "DC volts"),
    ("vsine", "0.1@1k", "sine source: peak volts@hertz"),
    ("isource", "1m", "DC amps"),
    ("vpulse", "0:5@1k", "pulse source: low:high@hertz"),
    ("vcvs", "10", "voltage gain"),
    ("vccs", "1m", "transconductance in siemens"),
    ("ccvs", "1k", "transresistance in ohms"),
    ("cccs", "10", "current gain"),
    ("spdt", "rest", "rest or thrown"),
    ("dpst", "rest", "rest or thrown"),
    ("dpdt", "rest", "rest or thrown"),
    (
        "button",
        "open",
        "how the push button is when not pressed: open or closed",
    ),
    (
        "diode",
        "generic",
        "generic, zener (5.1 V), or a model such as 1N4148, 1N4001 or 1N5819",
    ),
    ("npn", "generic", "generic, 2N3904, BC547B or TIP120"),
    ("pnp", "generic", "generic, 2N3906 or BC557B"),
    ("nmos", "generic", "generic, 2N7000 or IRF540N"),
    ("pmos", "generic", "generic"),
    ("njfet", "generic", "generic, 2N5457 or J111"),
    ("pjfet", "generic", "generic or 2N5460"),
    ("opamp", "TL072", OPAMPS),
    ("timer555", "default", "the word default"),
    ("tlc555", "default", "the word default"),
    ("lm393", "default", "the word default"),
    ("lm386", "default", "the word default"),
    ("lm7805", "default", "the word default"),
    ("lm317", "default", "the word default"),
    ("lm7812", "default", "the word default"),
    ("lm7815", "default", "the word default"),
    ("lm7905", "default", "the word default"),
    ("lm7912", "default", "the word default"),
    ("lm7915", "default", "the word default"),
    ("lm337", "default", "the word default"),
    ("lm1117", "default", "the word default"),
    (
        "electrolytic",
        "100u@25",
        "farads@voltage rating; the first net is the + pin",
    ),
    ("battery-clip", "9", "default, none, or the battery's volts"),
    ("barrel-jack", "9", "default, none, or the adapter's volts"),
    ("usb-power", "default", "default or none"),
    (
        "terminal2",
        "none",
        "none, or the volts of a supply plugged in",
    ),
    (
        "terminal3",
        "none",
        "none, or the volts each side of a split supply",
    ),
    ("header", "8", "how many pins, 1 to 40"),
    ("and", "default", "default, or a delay such as 10n"),
    ("or", "default", "default, or a delay such as 10n"),
    ("nand", "default", "default, or a delay such as 10n"),
    ("nor", "default", "default, or a delay such as 10n"),
    ("xor", "default", "default, or a delay such as 10n"),
    ("xnor", "default", "default, or a delay such as 10n"),
    ("not", "default", "default, or a delay such as 10n"),
    ("dff", "default", "default, or a delay such as 10n"),
    ("counter4", "default", "default, or a delay such as 10n"),
    ("clock", "1k", "frequency in hertz"),
    ("logicswitch", "low", "low or high"),
    ("logicled", "default", "the word default"),
    ("cd4066", "default", "the word default"),
    ("74hc595", "default", "the word default"),
    ("74hc165", "default", "the word default"),
    ("74hc138", "default", "the word default"),
    ("cd4511", "default", "the word default"),
    ("74hc151", "default", "the word default"),
    ("74hc157", "default", "the word default"),
    ("74hc14", "default", "the word default"),
    (
        "max7219",
        "default",
        "default, or the peak segment current in amps such as 20m",
    ),
    ("uln2003", "default", "the word default"),
    ("scr", "default", "the word default"),
    ("triac", "default", "the word default"),
    ("bridge", "default", "the word default"),
    ("tl431", "default", "the word default"),
    ("74hc4051", "default", "the word default"),
    ("led", "red", COLOURS),
    ("ledbar", "red", COLOURS),
    ("dip4", "default", "the word default"),
    ("dip8", "default", "the word default"),
    ("rgb-cathode", "default", "the word default"),
    ("rgb-anode", "default", "the word default"),
    ("7seg-cathode", "red", COLOURS),
    ("7seg-anode", "red", COLOURS),
    ("4digit-cathode", "red", COLOURS),
    ("4digit-anode", "red", COLOURS),
    (
        "atmega328p",
        "none",
        "none, or the name of a program file the circuit already has",
    ),
    (
        "atmega168",
        "none",
        "none, or the name of a program file the circuit already has",
    ),
];

/// What the value of a transformer is.
const TURNS: &str = "the turns ratio, primary to the whole secondary: 10:1 steps down";

/// What the value of a relay is.
const COIL: &str = "the coil voltage: 5, 12 or 24";

/// What the value of an op-amp is.
const OPAMPS: &str = "the part, one amplifier: TL072 or NE5532 for audio, LM358 for a \
                      single supply, or uA741";

/// What the value of a LED or display is.
const COLOURS: &str = "the colour: red, yellow, green, blue or white";

/// The kinds, values and pin orders, one per line, for the assistant.
pub(crate) fn help() -> String {
    KINDS
        .iter()
        .filter_map(|(word, example, meaning)| {
            let (kind, _) = build_kind(word, example).ok()?;
            let pins: Vec<&str> = kind.pins().iter().map(|p| p.name).collect();
            let how = if may_name_pins(&kind) {
                "name the pins used, as PIN=NET, from"
            } else {
                "pins in order:"
            };
            Some(format!(
                "- {word}: value is {meaning}; {how} {}",
                pins.join(" ")
            ))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_kind(word: &str, value: &str) -> Result<(K, String), String> {
    // "zener default" means the same as "diode zener".
    let value = if word == "zener" && value.eq_ignore_ascii_case("default") {
        "zener"
    } else {
        value
    };
    let word = usual_word(word);
    Ok(match word {
        "resistor" => resistor(value)?,
        "capacitor" => capacitor(value)?,
        "inductor" => inductor(value)?,
        "potentiometer" => potentiometer(value)?,
        "ldr" => ldr(value)?,
        "lamp" => lamp(value)?,
        "buzzer" => buzzer(value)?,
        "fuse" => fuse(value)?,
        "motor" => motor(value)?,
        "thermistor" => thermistor(value)?,
        "microphone" => microphone(value)?,
        "speaker" => speaker(value)?,
        "transformer" | "transformer-ct" => transformer(word, value)?,
        "optocoupler" => opto_coupler(value)?,
        "relay" | "relay-dpdt" => relay(word, value)?,
        "varcap" => variable_capacitor(value)?,
        "antenna" => (K::antenna(), "antenna".to_string()),
        "earphone" => (
            K::Earphone {
                capacitance: EARPHONE_CAPACITANCE,
            },
            "crystal earphone".to_string(),
        ),
        "switch" => switch(value)?,
        "vsource" => voltage_source(value)?,
        "vsine" => sine_source(value)?,
        "isource" => current_source(value)?,
        "diode" => diode(value)?,
        "npn" | "pnp" => bipolar(word, value)?,
        "nmos" | "pmos" => mosfet(word, value)?,
        "njfet" | "pjfet" => jfet(word, value)?,
        "opamp" => op_amp(value)?,
        "timer555" => (K::Timer555, "NE555 timer".to_string()),
        "tlc555" => (K::Tlc555, "TLC555 timer".to_string()),
        "lm393" => (K::Lm393, "LM393 comparator".to_string()),
        "lm386" => (K::Lm386, "LM386 audio amplifier".to_string()),
        "lm7805" => (K::Lm7805, "7805 regulator".to_string()),
        "lm317" => (K::Lm317, "LM317 regulator".to_string()),
        "lm1117" | "lm1117-3.3" | "lm1117-33" => regulator(RegulatorPart::Lm1117x33),
        "lm7812" => regulator(RegulatorPart::Lm7812),
        "lm7815" => regulator(RegulatorPart::Lm7815),
        "lm7905" => regulator(RegulatorPart::Lm7905),
        "lm7912" => regulator(RegulatorPart::Lm7912),
        "lm7915" => regulator(RegulatorPart::Lm7915),
        "lm337" => regulator(RegulatorPart::Lm337),
        "electrolytic" => electrolytic(value)?,
        "battery-clip" => connector(ConnectorForm::Battery, value)?,
        "barrel-jack" => connector(ConnectorForm::BarrelJack, value)?,
        "usb-power" => connector(ConnectorForm::UsbPower, value)?,
        "terminal2" => connector(ConnectorForm::Terminal2, value)?,
        "terminal3" => connector(ConnectorForm::Terminal3, value)?,
        "header" => header(value)?,
        "and" | "or" | "nand" | "nor" | "xor" | "xnor" => gate(word, value)?,
        "not" => (
            K::Inverter {
                delay: logic_delay(value)?,
            },
            "inverter".to_string(),
        ),
        "dff" => (
            K::DFlipFlop {
                delay: logic_delay(value)?,
            },
            "D flip-flop".to_string(),
        ),
        "counter4" => (
            K::Counter4 {
                delay: logic_delay(value)?,
            },
            "4-bit counter".to_string(),
        ),
        "clock" => clock(value)?,
        "logicswitch" => logic_switch(value)?,
        "logicled" => (K::LogicLed, "logic LED".to_string()),
        "vpulse" => pulse_source(value)?,
        "vcvs" => {
            let gain = number(value)?;
            (
                K::Vcvs { gain },
                format!("voltage-controlled voltage source ×{gain}"),
            )
        }
        "vccs" => {
            let g = number(value)?;
            (
                K::Vccs {
                    transconductance: g,
                },
                format!("voltage-controlled current source {}", format_value(g, "S")),
            )
        }
        "ccvs" => {
            let r = number(value)?;
            (
                K::Ccvs { transresistance: r },
                format!("current-controlled voltage source {}", format_value(r, "Ω")),
            )
        }
        "cccs" => {
            let gain = number(value)?;
            (
                K::Cccs { gain },
                format!("current-controlled current source ×{gain}"),
            )
        }
        "spdt" | "dpst" | "dpdt" => multi_switch(word, value)?,
        "button" => push_button(value)?,
        "74hc595" => (K::Hc595, "74HC595 shift register".to_string()),
        "74hc165" => logic_ic(LogicIc::Hc165),
        "74hc138" => logic_ic(LogicIc::Hc138),
        "cd4511" => logic_ic(LogicIc::Cd4511),
        "74hc151" => logic_ic(LogicIc::Hc151),
        "74hc157" => logic_ic(LogicIc::Hc157),
        "74hc14" => logic_ic(LogicIc::Hc14),
        "max7219" => {
            let segment_current = if value.eq_ignore_ascii_case("default") {
                MAX7219_DEFAULT_CURRENT
            } else {
                positive(value)?
            };
            (
                K::Max7219 { segment_current },
                "MAX7219 display driver".to_string(),
            )
        }
        "uln2003" => (K::Uln2003, "ULN2003 Darlington array".to_string()),
        "scr" => (K::Scr, "SCR (thyristor)".to_string()),
        "triac" => (K::Triac, "Triac".to_string()),
        "bridge" => (K::BridgeRectifier, "Bridge rectifier".to_string()),
        "tl431" => (K::Tl431, "TL431 shunt regulator".to_string()),
        "74hc4051" => (
            K::Hc4051 {
                r_on: HC4051_DEFAULT_R_ON,
            },
            "74HC4051 multiplexer".to_string(),
        ),
        "cd4066" => (
            K::Cd4066 {
                r_on: CD4066_DEFAULT_R_ON,
            },
            "CD4066 analog switch".to_string(),
        ),
        "led" => {
            let colour = led_colour(value)?;
            (K::Led { colour }, format!("{} LED", colour.name()))
        }
        "ledbar" => {
            let colour = led_colour(value)?;
            (
                K::LedBar { colour },
                format!("{} 10-segment LED bar", colour.name()),
            )
        }
        "dip4" | "dip8" => {
            let ways = if word == "dip4" { 4 } else { 8 };
            (
                K::DipSwitch {
                    ways,
                    closed: 0,
                    r_on: 0.01,
                    r_off: 1e9,
                },
                format!("{ways}-way DIP switch"),
            )
        }
        "rgb-cathode" | "rgb-anode" => {
            let common = if word.ends_with("cathode") {
                CommonPin::Cathode
            } else {
                CommonPin::Anode
            };
            (K::RgbLed { common }, format!("RGB LED, {}", common.name()))
        }
        "7seg-cathode" | "7seg-anode" | "4digit-cathode" | "4digit-anode" => {
            digit_display(word, value)?
        }
        "atmega328p" => microcontroller(Chip::Atmega328p, value)?,
        "atmega168" => microcontroller(Chip::Atmega168, value)?,
        other => {
            let words: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
            return Err(format!(
                "“{other}” is not a part I can add. Use: {}.",
                words.join(", ")
            ));
        }
    })
}

/// The value as a number, written such as 4k7.
fn number(value: &str) -> Result<f64, String> {
    parse_eng(value).map_err(|e| e.to_string())
}

/// [`number`], which must be above zero.
fn positive(value: &str) -> Result<f64, String> {
    number(value).and_then(|v| {
        if v > 0.0 && v.is_finite() {
            Ok(v)
        } else {
            Err("the value must be above zero.".to_string())
        }
    })
}

/// The word in KINDS for one a model often uses instead; others as they are.
fn usual_word(word: &str) -> &str {
    match word {
        "voltage" | "battery" | "dc" | "supply" | "vdc" | "voltagesource" => "vsource",
        "current" | "currentsource" => "isource",
        "sine" | "ac" | "vac" | "vsin" | "sinesource" | "signal" => "vsine",
        "cap" => "capacitor",
        "res" => "resistor",
        "ind" => "inductor",
        "pot" => "potentiometer",
        "photoresistor" | "photocell" | "light-dependent-resistor" => "ldr",
        "ntc" | "ntc-thermistor" => "thermistor",
        "bulb" => "lamp",
        "dc-motor" => "motor",
        "loudspeaker" => "speaker",
        "mic" | "electret" => "microphone",
        "7805" => "lm7805",
        "317" => "lm317",
        "595" | "hc595" => "74hc595",
        "bridge-rectifier" | "bridgerectifier" | "rectifier-bridge" => "bridge",
        "431" => "tl431",
        "165" | "hc165" => "74hc165",
        "138" | "hc138" => "74hc138",
        "4511" | "cd4511b" | "hc4511" => "cd4511",
        "151" | "hc151" => "74hc151",
        "157" | "hc157" => "74hc157",
        "14" | "hc14" | "7414" | "74hct14" => "74hc14",
        "4051" | "cd4051" | "hc4051" => "74hc4051",
        "7812" => "lm7812",
        "7815" => "lm7815",
        "7905" => "lm7905",
        "7912" => "lm7912",
        "7915" => "lm7915",
        "337" => "lm337",
        "1117" | "lm1117-3v3" => "lm1117",
        "xfmr" => "transformer",
        "opto-coupler" | "opto" | "optoisolator" | "opto-isolator" | "pc817" => "optocoupler",
        "spdt-relay" | "relay-spdt" => "relay",
        "variable-capacitor" | "variablecapacitor" | "varicap" | "trimmer" => "varcap",
        "aerial" => "antenna",
        "crystal-earphone" | "earpiece" => "earphone",
        "dpdt-relay" | "relay_dpdt" => "relay-dpdt",
        "transformer_ct" | "centre-tapped-transformer" | "center-tapped-transformer" => {
            "transformer-ct"
        }
        "bjt" | "npn_bjt" => "npn",
        "pulse" | "square" => "vpulse",
        "pushbutton" => "button",
        "zener" => "diode",
        "arduino" | "mcu" | "microcontroller" => "atmega328p",
        "dip-switch" | "dip" | "dipswitch" | "dip-4" => "dip4",
        "dip-8" => "dip8",
        "rgb" | "rgb-led" | "rgb-led-cathode" | "rgb-cc" => "rgb-cathode",
        "rgb-led-anode" | "rgb-ca" => "rgb-anode",
        "7seg_cathode" | "7segment-cathode" | "7seg-cc" => "7seg-cathode",
        "7seg_anode" | "7segment-anode" | "7seg-ca" => "7seg-anode",
        "4digit_cathode" | "4digit-cc" => "4digit-cathode",
        "4digit_anode" | "4digit-ca" => "4digit-anode",
        other => other,
    }
}

/// A regulator of the later kinds.
fn logic_ic(part: LogicIc) -> (K, String) {
    (K::LogicIc { part }, part.name().to_string())
}

fn regulator(part: RegulatorPart) -> (K, String) {
    (K::Regulator { part }, format!("{} regulator", part.name()))
}

/// An electrolytic capacitor, as farads and perhaps `@` its voltage rating.
fn electrolytic(value: &str) -> Result<(K, String), String> {
    let (farads, rating) = value.split_once('@').unwrap_or((value, "25"));
    let capacitance = positive(farads)?;
    let rating = positive(rating.trim_end_matches(['V', 'v']))?;
    Ok((
        K::Electrolytic {
            capacitance,
            rating,
            initial_voltage: None,
        },
        format!(
            "electrolytic capacitor {} {}",
            format_value(capacitance, "F"),
            format_value(rating, "V")
        ),
    ))
}

/// A connector with what is plugged into it: `none`, `default` or a voltage.
fn connector(form: ConnectorForm, value: &str) -> Result<(K, String), String> {
    let choices = crate::connectors::choices(form);
    let usual = match form {
        ConnectorForm::Battery => crate::connectors::NINE_VOLT,
        ConnectorForm::BarrelJack => crate::connectors::ADAPTER_9V,
        ConnectorForm::UsbPower => crate::connectors::CHARGER,
        _ => Plug::Nothing,
    };
    let plug = if value.eq_ignore_ascii_case("none") {
        Plug::Nothing
    } else if value.eq_ignore_ascii_case("default") {
        usual
    } else {
        let wanted = positive(value.trim_end_matches(['V', 'v']))?;
        if form == ConnectorForm::UsbPower {
            return Err("USB power is 5 V: give default or none.".into());
        }
        // The ready-made one of that voltage, or the first with it changed.
        let mut plug = choices
            .iter()
            .map(|c| c.1)
            .find(|p| matches!(p, Plug::Supply { volts, .. } if *volts == wanted))
            .or_else(|| choices.first().map(|c| c.1))
            .unwrap_or(Plug::Nothing);
        if let Plug::Supply { volts, .. } | Plug::Split { volts, .. } = &mut plug {
            *volts = wanted;
        }
        plug
    };
    let summary = format!(
        "{}, {}",
        crate::connectors::name(form),
        crate::connectors::summary(form, plug)
    );
    Ok((K::Connector { form, plug }, summary))
}

/// A pin header of so many pins.
fn header(value: &str) -> Result<(K, String), String> {
    let pins = value
        .parse()
        .ok()
        .filter(|n| (1..=MOST_HEADER_PINS).contains(n))
        .ok_or_else(|| format!("give how many pins, 1 to {MOST_HEADER_PINS}."))?;
    let form = ConnectorForm::Header { pins };
    Ok((
        K::Connector {
            form,
            plug: Plug::Nothing,
        },
        format!("pin header, {pins} pins"),
    ))
}

/// A resistor.
fn resistor(value: &str) -> Result<(K, String), String> {
    let v = positive(value)?;
    Ok((
        K::Resistor { resistance: v },
        format!("resistor {}", format_value(v, "Ω")),
    ))
}

/// A capacitor.
fn capacitor(value: &str) -> Result<(K, String), String> {
    let v = positive(value)?;
    Ok((
        K::Capacitor {
            capacitance: v,
            initial_voltage: None,
        },
        format!("capacitor {}", format_value(v, "F")),
    ))
}

/// An inductor.
fn inductor(value: &str) -> Result<(K, String), String> {
    let v = positive(value)?;
    Ok((
        K::Inductor {
            inductance: v,
            initial_current: None,
            resistance: 0.0,
        },
        format!("inductor {}", format_value(v, "H")),
    ))
}

/// A potentiometer.
fn potentiometer(value: &str) -> Result<(K, String), String> {
    let v = positive(value)?;
    Ok((
        K::Potentiometer {
            resistance: v,
            wiper: 0.5,
        },
        format!("potentiometer {}", format_value(v, "Ω")),
    ))
}

/// A filament lamp, by its rated volts and amps.
fn lamp(value: &str) -> Result<(K, String), String> {
    let (v, i) = if value.eq_ignore_ascii_case("default") {
        ("6", "0.2")
    } else {
        value
            .split_once('@')
            .ok_or("write the value as volts@amps, such as 6@0.2.")?
    };
    let (voltage, current) = (positive(v)?, positive(i)?);
    Ok((
        K::Lamp { voltage, current },
        format!(
            "{} {} lamp",
            format_value(voltage, "V"),
            format_value(current, "A")
        ),
    ))
}

/// A fuse, by its rating in amps.
fn fuse(value: &str) -> Result<(K, String), String> {
    let rating = if value.eq_ignore_ascii_case("default") {
        1.0
    } else {
        positive(value)?
    };
    Ok((
        K::Fuse { rating, r_on: 0.05 },
        format!("{} fuse", format_value(rating, "A")),
    ))
}

/// A buzzer, by its rated voltage.
fn buzzer(value: &str) -> Result<(K, String), String> {
    let voltage = if value.eq_ignore_ascii_case("default") {
        5.0
    } else {
        positive(value)?
    };
    Ok((
        K::Buzzer { voltage },
        format!("{} buzzer", format_value(voltage, "V")),
    ))
}

/// A DC motor, by its winding.
fn motor(value: &str) -> Result<(K, String), String> {
    let (r, l) = if value.eq_ignore_ascii_case("default") {
        ("10", "2m")
    } else {
        value
            .split_once('@')
            .ok_or("write the value as ohms@henries, such as 10@2m.")?
    };
    let (resistance, inductance) = (positive(r)?, positive(l)?);
    Ok((
        K::DcMotor {
            resistance,
            inductance,
        },
        format!("{} DC motor", format_value(resistance, "Ω")),
    ))
}

/// A light-dependent resistor, by the light on it.
fn ldr(value: &str) -> Result<(K, String), String> {
    let (least, most) = dunbrec_core::LDR_LUX_RANGE;
    let lux = if value.eq_ignore_ascii_case("default") {
        100.0
    } else {
        positive(value)?
    };
    if !(least..=most).contains(&lux) {
        return Err(format!("the light is {least} to {most} lux."));
    }
    Ok((
        K::Ldr { lux },
        format!("light-dependent resistor, {lux} lux"),
    ))
}

/// An NTC thermistor, by its resistance at 25 degrees and perhaps its beta.
fn thermistor(value: &str) -> Result<(K, String), String> {
    let (ohms, beta) = match value.split_once('@') {
        Some((ohms, beta)) => (ohms, positive(beta)?),
        None => (value, 3950.0),
    };
    let r25 = if ohms.eq_ignore_ascii_case("default") {
        10e3
    } else {
        positive(ohms)?
    };
    Ok((
        K::Thermistor { r25, beta },
        format!("{} NTC thermistor, B {beta}", format_value(r25, "Ω")),
    ))
}

/// An electret microphone.
fn microphone(value: &str) -> Result<(K, String), String> {
    let value = if value.eq_ignore_ascii_case("default") {
        "10u@1k"
    } else {
        value
    };
    let (amp, freq) = value
        .split_once('@')
        .ok_or("write the value as amps@frequency, such as 10u@1k.")?;
    let amplitude = parse_eng(amp).map_err(|e| e.to_string())?;
    let frequency = parse_eng(freq).map_err(|e| e.to_string())?;
    if !((0.0..=MICROPHONE_CURRENT).contains(&amplitude)
        && frequency > 0.0
        && frequency.is_finite())
    {
        return Err("the signal is 0 to 400u amps and the frequency above zero.".into());
    }
    Ok((
        K::Microphone {
            amplitude,
            frequency,
        },
        format!(
            "microphone, {} at {}",
            format_value(amplitude, "A"),
            format_value(frequency, "Hz")
        ),
    ))
}

/// A loudspeaker.
fn speaker(value: &str) -> Result<(K, String), String> {
    let v = if value.eq_ignore_ascii_case("default") {
        8.0
    } else {
        positive(value)?
    };
    Ok((
        K::Speaker { impedance: v },
        format!("{} speaker", format_value(v, "Ω")),
    ))
}

/// An opto-coupler, its transfer ratio given in percent.
fn opto_coupler(value: &str) -> Result<(K, String), String> {
    let percent = if value.eq_ignore_ascii_case("default") {
        100.0
    } else {
        positive(value.trim().trim_end_matches('%'))?
    };
    Ok((
        K::OptoCoupler {
            ratio: percent / 100.0,
        },
        format!("opto-coupler {percent}%"),
    ))
}

/// A transformer.
fn transformer(word: &str, value: &str) -> Result<(K, String), String> {
    let tapped = word == "transformer-ct";
    let mut kind = K::transformer(tapped);
    if let K::Transformer { ratio, .. } = &mut kind
        && !value.eq_ignore_ascii_case("default")
    {
        *ratio = parse_ratio(value).ok_or("write the turns ratio such as 10:1.")?;
    }
    let summary = transformer_summary(&kind);
    Ok((kind, summary))
}

/// A relay.
fn relay(word: &str, value: &str) -> Result<(K, String), String> {
    let form = if word == "relay" {
        RelayForm::Spdt
    } else {
        RelayForm::Dpdt
    };
    let volts = if value.eq_ignore_ascii_case("default") {
        5.0
    } else {
        crate::edits::coil_voltage(value)?
    };
    Ok((
        K::relay(form, volts),
        format!("{} relay, {} coil", form.name(), format_value(volts, "V")),
    ))
}

/// A variable capacitor.
fn variable_capacitor(value: &str) -> Result<(K, String), String> {
    let mut kind = K::variable_capacitor();
    if !value.eq_ignore_ascii_case("default") {
        let most = positive(value)?;
        if let K::VariableCapacitor {
            minimum, maximum, ..
        } = &mut kind
        {
            // A small one has a small least value too.
            *minimum = minimum.min(most / 20.0);
            *maximum = most;
        }
    }
    let most = match kind {
        K::VariableCapacitor { maximum, .. } => maximum,
        _ => 0.0,
    };
    let summary = format!("variable capacitor, up to {}", format_value(most, "F"));
    Ok((kind, summary))
}

/// A switch.
fn switch(value: &str) -> Result<(K, String), String> {
    let closed = match value.to_ascii_lowercase().as_str() {
        "closed" => true,
        "open" => false,
        _ => return Err("a switch is either open or closed.".into()),
    };
    Ok((
        K::Switch {
            closed,
            r_on: SWITCH_R_ON,
            r_off: SWITCH_R_OFF,
            momentary: false,
        },
        format!("switch, {}", value.to_ascii_lowercase()),
    ))
}

/// A DC voltage source.
fn voltage_source(value: &str) -> Result<(K, String), String> {
    let v = number(value)?;
    Ok((
        K::VoltageSource {
            waveform: Waveform::Dc(v),
        },
        format!("DC voltage source {}", format_value(v, "V")),
    ))
}

/// A sine source.
fn sine_source(value: &str) -> Result<(K, String), String> {
    let (amp, freq) = value
        .split_once('@')
        .ok_or("write the value as amplitude@frequency, such as 0.1@1k.")?;
    let amplitude = parse_eng(amp).map_err(|e| e.to_string())?;
    let frequency = parse_eng(freq).map_err(|e| e.to_string())?;
    if !(amplitude.is_finite() && frequency > 0.0 && frequency.is_finite()) {
        return Err("the amplitude must be a number and the frequency above zero.".into());
    }
    Ok((
        K::VoltageSource {
            waveform: Waveform::Sine {
                offset: 0.0,
                amplitude,
                frequency,
                delay: 0.0,
                damping: 0.0,
                phase: 0.0,
            },
        },
        format!(
            "sine source {} peak at {}",
            format_value(amplitude, "V"),
            format_value(frequency, "Hz")
        ),
    ))
}

/// A DC current source.
fn current_source(value: &str) -> Result<(K, String), String> {
    let v = number(value)?;
    Ok((
        K::CurrentSource {
            waveform: Waveform::Dc(v),
        },
        format!("DC current source {}", format_value(v, "A")),
    ))
}

/// A diode.
fn diode(value: &str) -> Result<(K, String), String> {
    let value = if value.eq_ignore_ascii_case("zener") {
        GENERIC_ZENER
    } else {
        value
    };
    let model = model_name(value, ModelKind::Diode, GENERIC_DIODE, |m| K::Diode {
        model: m,
    })?;
    Ok((
        K::Diode {
            model: model.clone(),
        },
        format!("diode {model}"),
    ))
}

/// A bipolar transistor.
fn bipolar(word: &str, value: &str) -> Result<(K, String), String> {
    let (polarity, expected, generic) = if word == "npn" {
        (Polarity::N, ModelKind::Npn, GENERIC_NPN)
    } else {
        (Polarity::P, ModelKind::Pnp, GENERIC_PNP)
    };
    let model = model_name(value, expected, generic, |m| K::Bjt { polarity, model: m })?;
    Ok((
        K::Bjt {
            polarity,
            model: model.clone(),
        },
        format!("{word} transistor {model}"),
    ))
}

/// A MOSFET.
fn mosfet(word: &str, value: &str) -> Result<(K, String), String> {
    let (polarity, expected, generic) = if word == "nmos" {
        (Polarity::N, ModelKind::Nmos, GENERIC_NMOS)
    } else {
        (Polarity::P, ModelKind::Pmos, GENERIC_PMOS)
    };
    let model = model_name(value, expected, generic, |m| K::Mosfet {
        polarity,
        model: m,
    })?;
    Ok((
        K::Mosfet {
            polarity,
            model: model.clone(),
        },
        format!("{word} {model}"),
    ))
}

/// A junction FET.
fn jfet(word: &str, value: &str) -> Result<(K, String), String> {
    let (polarity, expected, generic) = if word == "njfet" {
        (Polarity::N, ModelKind::Njf, GENERIC_NJF)
    } else {
        (Polarity::P, ModelKind::Pjf, GENERIC_PJF)
    };
    let model = model_name(value, expected, generic, |m| K::Jfet { polarity, model: m })?;
    Ok((
        K::Jfet {
            polarity,
            model: model.clone(),
        },
        format!("{word} {model}"),
    ))
}

/// An op-amp.
fn op_amp(value: &str) -> Result<(K, String), String> {
    let canonical = dunbrec_core::schematic::opamp_subckt(value).map(|(name, _)| name);
    let part = OPAMP_PARTS
        .iter()
        .find(|p| {
            canonical.is_some()
                && dunbrec_core::schematic::opamp_subckt(p).map(|(name, _)| name) == canonical
        })
        .ok_or_else(|| {
            format!(
                "there is no op-amp called {value}; use one of {}.",
                OPAMP_PARTS.join(", ")
            )
        })?;
    Ok((
        K::OpAmp {
            part: part.to_string(),
        },
        format!("op-amp {part}"),
    ))
}

/// A logic gate.
fn gate(word: &str, value: &str) -> Result<(K, String), String> {
    let op = match word {
        "and" => GateOp::And,
        "or" => GateOp::Or,
        "nand" => GateOp::Nand,
        "nor" => GateOp::Nor,
        "xor" => GateOp::Xor,
        _ => GateOp::Xnor,
    };
    Ok((
        K::Gate {
            op,
            delay: logic_delay(value)?,
        },
        format!("{} gate", word.to_ascii_uppercase()),
    ))
}

/// A logic clock.
fn clock(value: &str) -> Result<(K, String), String> {
    let f = positive(value)?;
    Ok((
        K::Clock {
            frequency: f,
            duty: 0.5,
        },
        format!("clock {}", format_value(f, "Hz")),
    ))
}

/// A logic switch.
fn logic_switch(value: &str) -> Result<(K, String), String> {
    let high = match value.to_ascii_lowercase().as_str() {
        "high" => true,
        "low" => false,
        _ => return Err("a logic switch is either low or high.".into()),
    };
    Ok((
        K::LogicSwitch { high },
        format!("logic switch, {}", value.to_ascii_lowercase()),
    ))
}

/// A switch with more than one contact.
fn multi_switch(word: &str, value: &str) -> Result<(K, String), String> {
    let form = match word {
        "spdt" => SwitchForm::Spdt,
        "dpst" => SwitchForm::Dpst,
        _ => SwitchForm::Dpdt,
    };
    let thrown = match value.to_ascii_lowercase().as_str() {
        "rest" => false,
        "thrown" => true,
        _ => return Err("the switch is either rest or thrown.".into()),
    };
    Ok((
        K::MultiSwitch {
            form,
            thrown,
            r_on: SWITCH_R_ON,
            r_off: SWITCH_R_OFF,
        },
        format!("{} switch", form.name()),
    ))
}

/// A push button.
fn push_button(value: &str) -> Result<(K, String), String> {
    let closed = match value.to_ascii_lowercase().as_str() {
        "closed" => true,
        "open" => false,
        _ => return Err("a push button rests either open or closed.".into()),
    };
    Ok((
        K::Switch {
            closed,
            r_on: SWITCH_R_ON,
            r_off: SWITCH_R_OFF,
            momentary: true,
        },
        format!(
            "push button, normally {}",
            if closed { "closed" } else { "open" }
        ),
    ))
}

/// A 7-segment display of one digit or four.
fn digit_display(word: &str, value: &str) -> Result<(K, String), String> {
    let colour = led_colour(value)?;
    let common = if word.ends_with("cathode") {
        CommonPin::Cathode
    } else {
        CommonPin::Anode
    };
    let (kind, what) = if word.starts_with('7') {
        (K::SevenSegment { colour, common }, "7-segment display")
    } else {
        (K::FourDigit { colour, common }, "4-digit display")
    };
    Ok((kind, format!("{} {what}, {}", colour.name(), common.name())))
}

/// A microcontroller and its program.
fn microcontroller(chip: Chip, value: &str) -> Result<(K, String), String> {
    let firmware = if value.eq_ignore_ascii_case("none") {
        String::new()
    } else {
        value.to_string()
    };
    let program = if firmware.is_empty() {
        "no program yet"
    } else {
        value
    };
    let summary = format!("{} microcontroller, {program}", chip.name());
    Ok((
        K::Mcu {
            firmware,
            clock: DEFAULT_MCU_CLOCK,
            chip,
        },
        summary,
    ))
}

/// "transformer 10:1", for the card.
fn transformer_summary(kind: &K) -> String {
    match kind {
        K::Transformer {
            ratio,
            centre_tapped,
            ..
        } => {
            let tapped = if *centre_tapped { "centre-tapped " } else { "" };
            format!("{tapped}transformer {}", format_ratio(*ratio))
        }
        other => crate::properties::kind_name(other).to_string(),
    }
}

/// The colour of a LED: its name, or the word `default` for red.
fn led_colour(value: &str) -> Result<LedColour, String> {
    if value.eq_ignore_ascii_case("default") {
        return Ok(LedColour::Red);
    }
    LedColour::ALL
        .into_iter()
        .find(|c| c.name().eq_ignore_ascii_case(value))
        .ok_or_else(|| "the colour is red, yellow, green, blue or white.".into())
}

/// A square-wave voltage source from `low:high@frequency`.
fn pulse_source(value: &str) -> Result<(K, String), String> {
    let form = "write the value as low:high@frequency, such as 0:5@1k.";
    let (levels, frequency) = value.split_once('@').ok_or(form)?;
    let (low, high) = levels.split_once(':').ok_or(form)?;
    let number = |text: &str| parse_eng(text).map_err(|e| e.to_string());
    let (low, high, frequency) = (number(low)?, number(high)?, number(frequency)?);
    if !(low.is_finite() && high.is_finite() && frequency > 0.0 && frequency.is_finite()) {
        return Err("the levels must be numbers and the frequency above zero.".into());
    }
    let period = 1.0 / frequency;
    // Edges of a microsecond, shorter for a very fast one.
    let edge = (period / 100.0).min(1e-6);
    Ok((
        K::VoltageSource {
            waveform: Waveform::Pulse {
                v1: low,
                v2: high,
                delay: 0.0,
                rise: edge,
                fall: edge,
                width: period / 2.0 - edge,
                period,
            },
        },
        format!(
            "pulse source {} to {} at {}",
            format_value(low, "V"),
            format_value(high, "V"),
            format_value(frequency, "Hz")
        ),
    ))
}

/// The delay of a logic part: the word `default`, or seconds.
fn logic_delay(value: &str) -> Result<f64, String> {
    if value.eq_ignore_ascii_case("default") {
        return Ok(DEFAULT_LOGIC_DELAY);
    }
    match parse_eng(value) {
        Ok(v) if v > 0.0 && v.is_finite() => Ok(v),
        Ok(_) => Err("the delay must be above zero.".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// The library's spelling of the model `value` (or the generic model for
/// the word `generic`), if it exists and is the `expected` kind of model.
fn model_name(
    value: &str,
    expected: ModelKind,
    generic: &str,
    make: impl Fn(String) -> K,
) -> Result<String, String> {
    let name = if value.eq_ignore_ascii_case("generic") {
        generic.to_string()
    } else {
        value.to_string()
    };
    let mut probe = Schematic::new();
    library::ensure_model(&mut probe, &make(name.clone()));
    match probe.models.get(&name) {
        None => Err(format!(
            "there is no model called {value}; use generic or a library part number."
        )),
        Some(m) if m.kind != expected => Err(format!("{value} is not the right kind of model.")),
        Some(m) => Ok(m.name.clone()),
    }
}

/// How a net a new part asks for relates to the circuit.
#[derive(Debug, Clone)]
enum Net {
    /// A net the circuit already has.
    Existing {
        old: NodeId,
        name: String,
        labelled: bool,
    },
    /// A net only the new parts share.
    New,
}

fn classify(before: &Netlist, net: &str) -> Net {
    match before
        .nodes
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, n)| n.name.eq_ignore_ascii_case(net))
    {
        Some((i, n)) => Net::Existing {
            old: NodeId(i),
            name: n.name.clone(),
            // A bus tap's name is no use to a new label: it would not join.
            labelled: n.labelled && !n.tap,
        },
        None => Net::New,
    }
}

/// Add `parts` to `s`. A part with two pins that join nets the circuit
/// already has is drawn next to them with real wires; any other part goes in
/// empty space below the drawing with net labels. Returns notes saying what
/// was done. If anything is wrong, `s` may have been changed: callers use a
/// copy first (see [`check_add`]).
pub(crate) fn add_parts(s: &mut Schematic, parts: &[NewPart]) -> Result<Vec<String>, String> {
    let mut taken: HashSet<String> = s
        .components
        .iter()
        .map(|c| c.designator.to_ascii_uppercase())
        .collect();
    for p in parts {
        if !taken.insert(p.designator.to_ascii_uppercase()) {
            return Err(format!("There is already a part called {}.", p.designator));
        }
    }

    for p in parts {
        if let K::Mcu { firmware, .. } = &p.kind
            && !firmware.is_empty()
            && !s.sources.contains_key(firmware)
        {
            let have: Vec<&str> = s.sources.keys().map(String::as_str).collect();
            let have = if have.is_empty() {
                "none".to_string()
            } else {
                format!("none, or one of {}", have.join(", "))
            };
            return Err(format!(
                "{}: there is no program file called {firmware}; use {have}.",
                p.designator
            ));
        }
    }

    let before = build_netlist(s);
    // A pin of a part already there stands for the net it is on, and a pin
    // of another new part for the net that one is given.
    let mut parts = parts.to_vec();
    let unshown = crate::assistant::unshown_nets(s, &before);
    set_apart(&before, &unshown, &mut parts);
    name_chips(&before, &mut parts)?;
    join_new_pins(&mut parts);
    for net in parts.iter_mut().flat_map(|p| &mut p.nets) {
        if let Some(name) = net_of_pin(&before, net) {
            *net = name;
        }
    }
    let parts = &parts[..];
    let mut nets: HashMap<String, Net> = HashMap::new();
    for net in parts.iter().flat_map(|p| &p.nets) {
        if !is_ground(net) && net != UNJOINED {
            nets.entry(net.clone())
                .or_insert_with(|| classify(&before, net));
        }
    }

    let mut notes: Vec<String> = apart(&before, parts, &nets).into_iter().collect();
    let mut leftover: Vec<&NewPart> = parts.iter().collect();
    // In turns, as long as one gets somewhere: a part drawn by one turn may
    // be what another needs in order to be wired.
    // Before anything else takes their places: matching chains from
    // neighbouring pins, lined up together.
    rows::draw_rows(s, &before, &nets, parts, &mut leftover, &mut notes);
    let mut now = build_netlist(s);
    let mut seen = as_drawn(&before, &now, &nets);
    loop {
        let waiting = leftover.len();
        let map = NodeMap::new(s, &now);
        leftover.retain(|p| match try_wire(s, &now, &map, &seen, p) {
            Some(note) => {
                notes.push(note);
                false
            }
            None => true,
        });
        for chain in chains(&seen, parts, &leftover) {
            if let Some(note) = draw_chain(s, &now, &map, &seen, &chain) {
                notes.push(note);
                leftover.retain(|p| chain.links.iter().all(|l| l.part != *p));
            }
        }
        // Then the parts with more pins, each seeing those before it.
        leftover.retain(|p| {
            let now = build_netlist(s);
            let seen = as_drawn(&before, &now, &nets);
            let map = NodeMap::new(s, &now);
            match try_wire_many(s, &now, &map, &seen, p) {
                Some(note) => {
                    notes.push(note);
                    false
                }
                None => true,
            }
        });
        if leftover.len() == waiting || leftover.is_empty() {
            break;
        }
        now = build_netlist(s);
        seen = as_drawn(&before, &now, &nets);
    }
    if !leftover.is_empty() && !place_tidy(s, &before, &nets, &leftover, &mut notes) {
        place_with_labels(s, &before, &nets, &leftover, &mut notes);
    }
    for p in parts {
        library::ensure_model(s, &p.kind);
    }
    verify(s, &before, parts, &nets)?;
    Ok(notes)
}

/// What starts a note that the card must make stand out.
pub(crate) const WARNING: &str = "Warning: ";

/// A warning if some of the new parts would join the circuit nowhere but at
/// ground, most often because a net's name was made up. Parts that share a
/// new net are taken together; a group with a source of its own (or a
/// microcontroller, powered without wiring) is a circuit by itself.
fn apart(before: &Netlist, parts: &[NewPart], nets: &HashMap<String, Net>) -> Option<String> {
    if before.elements.is_empty() {
        return None;
    }
    let shared = |a: &NewPart, b: &NewPart| {
        a.nets
            .iter()
            .any(|n| n != UNJOINED && !is_ground(n) && b.nets.contains(n))
    };
    let source = |kind: &K| {
        matches!(
            kind,
            K::VoltageSource { .. }
                | K::CurrentSource { .. }
                | K::Antenna { .. }
                | K::Clock { .. }
                | K::LogicSwitch { .. }
                | K::Mcu { .. }
        )
    };
    let mut seen = vec![false; parts.len()];
    let mut loose: Vec<&str> = Vec::new();
    let mut grounded = false;
    for first in 0..parts.len() {
        if std::mem::replace(&mut seen[first], true) {
            continue;
        }
        let mut group = vec![first];
        let mut next = 0;
        while next < group.len() {
            for other in 0..parts.len() {
                if !seen[other] && shared(&parts[group[next]], &parts[other]) {
                    seen[other] = true;
                    group.push(other);
                }
            }
            next += 1;
        }
        let all_nets = || group.iter().flat_map(|&i| &parts[i].nets);
        let joined = all_nets().any(|n| matches!(nets.get(n), Some(Net::Existing { .. })));
        if !joined && !group.iter().any(|&i| source(&parts[i].kind)) {
            grounded |= all_nets().any(|n| is_ground(n));
            group.sort_unstable();
            loose.extend(group.iter().map(|&i| parts[i].designator.as_str()));
        }
    }
    if loose.is_empty() {
        return None;
    }
    let how = if grounded {
        "only at ground"
    } else {
        "nowhere"
    };
    Some(format!(
        "{WARNING}{} would join the rest of the circuit {how}. Check the net names before you \
         apply.",
        loose.join(", ")
    ))
}

/// Rename any net of the new parts that has one of the `unshown` names, so
/// that it is a net of their own. Left alone it would join them to whatever
/// pin happens to have that automatic name.
fn set_apart(before: &Netlist, unshown: &[String], parts: &mut [NewPart]) {
    let mut taken: HashSet<String> = before
        .nodes
        .iter()
        .map(|n| &n.name)
        .chain(parts.iter().flat_map(|p| &p.nets))
        .map(|n| n.to_ascii_uppercase())
        .collect();
    let mut renamed: HashMap<String, String> = HashMap::new();
    for net in parts.iter_mut().flat_map(|p| &mut p.nets) {
        if !unshown.iter().any(|u| u.eq_ignore_ascii_case(net)) {
            continue;
        }
        let new = renamed.entry(net.to_ascii_uppercase()).or_insert_with(|| {
            let mut new = format!("NET_{net}");
            while !taken.insert(new.to_ascii_uppercase()) {
                new.push('x');
            }
            new
        });
        net.clone_from(new);
    }
}

/// What a model may put between a part and its pin: `U1.D9`, `U1:D9`.
const PIN_MARKS: [char; 2] = ['.', ':'];

/// A net that reads like a microcontroller's pin means that pin, and is
/// rewritten as `DESIGNATOR.PIN`: taken as a new net, the parts on it would
/// look joined to the chip without being so. That is `U1:D9`, `U1_D9` or
/// `U1-D9`, and a pin alone (`D9`, `A0`). A net the circuit already has by
/// that name keeps it. A pin alone also stays a net if the circuit has no
/// chip, or a new part uses it for its own pin of that name (`A1=A1` on a LED
/// bar) or a new chip is on it; with more than one chip there is no telling
/// which is meant.
fn name_chips(before: &Netlist, parts: &mut [NewPart]) -> Result<(), String> {
    let is_chip = |kind: &K| matches!(kind, K::Mcu { .. });
    let chips: Vec<String> = before
        .elements
        .iter()
        .filter(|e| is_chip(&e.kind))
        .map(|e| e.designator.clone())
        .chain(
            parts
                .iter()
                .filter(|p| is_chip(&p.kind))
                .map(|p| p.designator.clone()),
        )
        .collect();
    let Some(chip) = chips.first() else {
        return Ok(());
    };
    let chip_pins = K::Mcu {
        firmware: String::new(),
        clock: DEFAULT_MCU_CLOCK,
        chip: Default::default(),
    }
    .pins();
    let existing = |net: &str| {
        before
            .nodes
            .iter()
            .any(|n| n.name.eq_ignore_ascii_case(net))
    };
    for net in parts.iter_mut().flat_map(|p| &mut p.nets) {
        let Some((designator, pin)) = net.split_once(['.', ':', '_', '-']) else {
            continue;
        };
        let chip = chips.iter().find(|c| c.eq_ignore_ascii_case(designator));
        let pin = chip_pins.iter().find(|p| p.name.eq_ignore_ascii_case(pin));
        if let (Some(chip), Some(pin)) = (chip, pin)
            && !existing(net)
        {
            *net = format!("{chip}.{}", pin.name);
        }
    }
    let is_real_net = |net: &str| {
        existing(net)
            || parts.iter().any(|p| {
                p.kind
                    .pins()
                    .iter()
                    .zip(&p.nets)
                    .any(|(pin, n)| n == net && (is_chip(&p.kind) || pin.name == net))
            })
    };
    let bare: HashSet<String> = parts
        .iter()
        .flat_map(|p| &p.nets)
        .filter(|net| {
            chip_pins.iter().any(|p| p.name.eq_ignore_ascii_case(net)) && !is_real_net(net)
        })
        .cloned()
        .collect();
    if chips.len() > 1
        && let Some(net) = bare.iter().min()
    {
        return Err(format!(
            "“{net}” could be a pin of {}: write it with the chip’s name, such as {chip}.{net}.",
            chips.join(" or ")
        ));
    }
    for net in parts.iter_mut().flat_map(|p| &mut p.nets) {
        if bare.contains(net) {
            *net = format!("{chip}.{net}");
        }
    }
    Ok(())
}

/// The part and pin that `net` refers to, if it reads `DESIGNATOR.PIN` for
/// one of the new parts.
fn new_pin(parts: &[NewPart], net: &str) -> Option<(usize, usize)> {
    let (designator, pin) = net.split_once(PIN_MARKS)?;
    let part = parts
        .iter()
        .position(|p| p.designator.eq_ignore_ascii_case(designator))?;
    let pins = parts[part].kind.pins();
    let pin = pins.iter().position(|p| p.name.eq_ignore_ascii_case(pin))?;
    Some((part, pin))
}

/// Where a new part's net names a pin of another new part, put both on one
/// net: the one that pin was given, or a new one if it was given none.
fn join_new_pins(parts: &mut [NewPart]) {
    for i in 0..parts.len() {
        for j in 0..parts[i].nets.len() {
            let Some((part, pin)) = new_pin(parts, &parts[i].nets[j]) else {
                continue;
            };
            let given = &parts[part].nets[pin];
            if given == UNJOINED || new_pin(parts, given).is_some() {
                let p = &parts[part];
                parts[part].nets[pin] = format!("{}_{}", p.designator, p.kind.pins()[pin].name);
            }
            let net = parts[part].nets[pin].clone();
            parts[i].nets[j] = net;
        }
    }
}

/// The name of the net that pin `PIN` of the part `DESIGNATOR` is on, if
/// `net` reads `DESIGNATOR.PIN` and is not itself the name of a net.
fn net_of_pin(before: &Netlist, net: &str) -> Option<String> {
    if before
        .nodes
        .iter()
        .any(|n| n.name.eq_ignore_ascii_case(net))
    {
        return None;
    }
    let (designator, pin) = net.split_once(PIN_MARKS)?;
    let element = before
        .elements
        .iter()
        .find(|e| e.designator.eq_ignore_ascii_case(designator))?;
    let at = element
        .kind
        .pins()
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(pin))?;
    Some(before.nodes[element.nodes[at].0].name.clone())
}

/// Draw the parts in free space below the drawing, each pin on a stub that
/// ends in a net label (or a ground symbol).
fn place_with_labels(
    s: &mut Schematic,
    before: &Netlist,
    nets: &HashMap<String, Net>,
    parts: &[&NewPart],
    notes: &mut Vec<String>,
) {
    struct Anchor {
        label: String,
        component: ComponentId,
        pin: usize,
    }
    let mut anchors: Vec<Anchor> = Vec::new();
    let mut label_of: HashMap<String, String> = HashMap::new();
    let mut used: HashSet<String> = s.labels.iter().map(|l| l.name.clone()).collect();
    for net in parts.iter().flat_map(|p| &p.nets) {
        if is_ground(net) || net == UNJOINED || label_of.contains_key(net) {
            continue;
        }
        let label = match nets.get(net) {
            Some(Net::Existing {
                name,
                labelled: true,
                ..
            }) => name.clone(),
            // A net the circuit never named gets a label on one of its pins.
            Some(Net::Existing { old, name, .. }) => {
                let spot = before.elements.iter().find_map(|e| {
                    e.nodes
                        .iter()
                        .position(|id| id == old)
                        .map(|pin| (e.component, pin))
                });
                match spot {
                    Some((component, pin)) => {
                        let mut label = format!("X_{name}");
                        while !used.insert(label.clone()) {
                            label.push('x');
                        }
                        anchors.push(Anchor {
                            label: label.clone(),
                            component,
                            pin,
                        });
                        label
                    }
                    None => name.clone(),
                }
            }
            _ => net.clone(),
        };
        label_of.insert(net.clone(), label);
    }

    let layout_parts: Vec<Part> = parts
        .iter()
        .map(|p| Part {
            designator: p.designator.clone(),
            kind: p.kind.clone(),
            nets: p
                .nets
                .iter()
                .map(|n| label_of.get(n).cloned().unwrap_or_else(|| n.clone()))
                .collect(),
            position: None,
            rotation: Rotation::R0,
        })
        .collect();
    paste(s, &layout::layout(&layout_parts, ModelLibrary::new()));

    for a in &anchors {
        let Some(c) = s.component(a.component) else {
            continue;
        };
        let Some((def, at)) = c.pin_positions().nth(a.pin) else {
            continue;
        };
        let away = pin_direction(c, def.offset);
        let stub = Seg {
            a: at,
            b: step(at, away, STUB),
        };
        // A stub that would run into something would join it: then the name
        // goes on the pin itself.
        let blocked = points_of(s).any(|p| p != at && on(&stub, p))
            || s.wires.iter().any(|w| on(&Seg { a: w.a, b: w.b }, stub.b));
        let end = if blocked { at } else { stub.b };
        if end != at {
            s.add_wire(at, end);
        }
        s.add_label(a.label.clone(), end);
        notes.push(format!(
            "Named a net {} so the new parts can join it.",
            a.label
        ));
    }
    let names: Vec<&str> = parts.iter().map(|p| p.designator.as_str()).collect();
    notes.push(format!(
        "{} placed below the drawing and joined by net labels{}.",
        names.join(", "),
        if parts.len() == 1 {
            ""
        } else {
            " (move them if you want it tidier)"
        }
    ));
}

/// Copy a drawing made on its own into `s`, in the free space below what is
/// already drawn.
fn paste(s: &mut Schematic, placed: &Schematic) {
    let (dx, mut dy) = free_space_below(s);
    // A large part reaches well above and beside where it is placed.
    if let (Some(floor), Some(ceiling)) = (
        points_of(s).map(|p| p.y).max(),
        points_of(placed).map(|p| p.y).min(),
    ) {
        dy = dy.max(floor + CLEARANCE - ceiling);
    }
    let shift = |p: Point| Point::new(p.x + dx, p.y + dy);
    for c in &placed.components {
        let id = s.add_component_named(c.kind.clone(), c.designator.clone(), shift(c.position));
        if let Some(new) = s.component_mut(id) {
            new.rotation = c.rotation;
            new.mirrored = c.mirrored;
        }
    }
    for w in &placed.wires {
        s.add_wire(shift(w.a), shift(w.b));
    }
    for l in &placed.labels {
        s.add_label(l.name.clone(), shift(l.position));
    }
}

/// Draw parts that only join each other (and ground) the way a person would:
/// rails, columns and real wires. Only used when the result passes the same
/// check as everything else; otherwise `s` is left alone and false returned.
fn place_tidy(
    s: &mut Schematic,
    before: &Netlist,
    nets: &HashMap<String, Net>,
    parts: &[&NewPart],
    notes: &mut Vec<String>,
) -> bool {
    let only_new = parts
        .iter()
        .flat_map(|p| &p.nets)
        .all(|n| is_ground(n) || matches!(nets.get(n), Some(Net::New)));
    if !only_new {
        return false;
    }
    let layout_parts: Vec<Part> = parts
        .iter()
        .map(|p| Part {
            designator: p.designator.clone(),
            kind: p.kind.clone(),
            nets: p.nets.clone(),
            position: None,
            rotation: Rotation::R0,
        })
        .collect();
    let Some(drawing) = tidy::tidy(&layout_parts, ModelLibrary::new()) else {
        return false;
    };
    let mut trial = s.clone();
    paste(&mut trial, &drawing);
    for p in parts {
        library::ensure_model(&mut trial, &p.kind);
    }
    let owned: Vec<NewPart> = parts.iter().map(|p| (*p).clone()).collect();
    if verify(&trial, before, &owned, nets).is_err() {
        return false;
    }
    *s = trial;
    let names: Vec<&str> = parts.iter().map(|p| p.designator.as_str()).collect();
    notes.push(format!(
        "{} drawn below the drawing with wires, a supply rail and ground symbols.",
        names.join(", ")
    ));
    true
}

/// Every point a drawing reaches: its pins, wire ends and labels.
fn points_of(s: &Schematic) -> impl Iterator<Item = Point> + '_ {
    let pins = s
        .components
        .iter()
        .flat_map(|c| c.pin_positions().map(|(_, at)| at).collect::<Vec<_>>());
    pins.chain(s.wires.iter().flat_map(|w| [w.a, w.b]))
        .chain(s.labels.iter().map(|l| l.position))
        .chain(s.buses.iter().flat_map(|b| [b.a, b.b]))
}

/// Where the labelled parts start: under everything that is drawn, at its left.
fn free_space_below(s: &Schematic) -> (i32, i32) {
    let mut points: Vec<Point> = s.components.iter().map(|c| c.position).collect();
    points.extend(s.wires.iter().flat_map(|w| [w.a, w.b]));
    points.extend(s.labels.iter().map(|l| l.position));
    points.extend(s.buses.iter().flat_map(|b| [b.a, b.b]));
    match (
        points.iter().map(|p| p.x).min(),
        points.iter().map(|p| p.y).max(),
    ) {
        (Some(x), Some(y)) => (x, y + GAP),
        _ => (0, 0),
    }
}

// ---- drawing a part with real wires ----

/// An axis-aligned wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Seg {
    a: Point,
    b: Point,
}

impl Seg {
    fn horizontal(&self) -> bool {
        self.a.y == self.b.y
    }
    fn vertical(&self) -> bool {
        self.a.x == self.b.x
    }
    fn x_range(&self) -> (i32, i32) {
        (self.a.x.min(self.b.x), self.a.x.max(self.b.x))
    }
    fn y_range(&self) -> (i32, i32) {
        (self.a.y.min(self.b.y), self.a.y.max(self.b.y))
    }
    fn length(&self) -> i32 {
        (self.a.x - self.b.x).abs() + (self.a.y - self.b.y).abs()
    }
}

/// An open rectangle (its edges are not inside it).
#[derive(Debug, Clone, Copy)]
struct Area {
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
}

impl Area {
    fn crossed_by(&self, s: &Seg) -> bool {
        let (sx0, sx1) = s.x_range();
        let (sy0, sy1) = s.y_range();
        if s.horizontal() {
            self.y0 < sy0 && sy0 < self.y1 && sx1 > self.x0 && sx0 < self.x1
        } else if s.vertical() {
            self.x0 < sx0 && sx0 < self.x1 && sy1 > self.y0 && sy0 < self.y1
        } else {
            true
        }
    }

    fn overlaps(&self, o: &Area) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
}

/// The space a drawn part takes, between and around its pins.
fn body_of(pins: &[Point], ground: bool) -> Area {
    let x0 = pins.iter().map(|p| p.x).min().unwrap_or(0);
    let x1 = pins.iter().map(|p| p.x).max().unwrap_or(0);
    let y0 = pins.iter().map(|p| p.y).min().unwrap_or(0);
    let y1 = pins.iter().map(|p| p.y).max().unwrap_or(0);
    if ground {
        return Area {
            x0: x0 - 1,
            x1: x0 + 1,
            y0,
            y1: y0 + 3,
        };
    }
    let pad = |lo: i32, hi: i32| if lo == hi { (lo - 1, hi + 1) } else { (lo, hi) };
    let (ax0, ax1) = pad(x0, x1);
    let (ay0, ay1) = pad(y0, y1);
    Area {
        x0: ax0,
        x1: ax1,
        y0: ay0,
        y1: ay1,
    }
}

fn collinear_overlap(a: &Seg, b: &Seg) -> bool {
    if a.horizontal() && b.horizontal() && a.a.y == b.a.y {
        let ((a0, a1), (b0, b1)) = (a.x_range(), b.x_range());
        return a0.max(b0) < a1.min(b1);
    }
    if a.vertical() && b.vertical() && a.a.x == b.a.x {
        let ((a0, a1), (b0, b1)) = (a.y_range(), b.y_range());
        return a0.max(b0) < a1.min(b1);
    }
    false
}

fn crosses(a: &Seg, b: &Seg) -> bool {
    let (h, v) = if a.horizontal() && b.vertical() {
        (a, b)
    } else if a.vertical() && b.horizontal() {
        (b, a)
    } else {
        return false;
    };
    let (hx0, hx1) = h.x_range();
    let (vy0, vy1) = v.y_range();
    hx0 < v.a.x && v.a.x < hx1 && vy0 < h.a.y && h.a.y < vy1
}

/// The ways to run a wire from pin `p` to target `t` with right angles.
fn routes(p: Point, t: Point) -> Vec<Vec<Seg>> {
    if p == t {
        return vec![Vec::new()];
    }
    if p.x == t.x || p.y == t.y {
        return vec![vec![Seg { a: p, b: t }]];
    }
    let across = Point::new(t.x, p.y);
    let up = Point::new(p.x, t.y);
    vec![
        vec![Seg { a: p, b: across }, Seg { a: across, b: t }],
        vec![Seg { a: p, b: up }, Seg { a: up, b: t }],
    ]
}

/// Points of the pins of existing parts on the net `old`.
fn pin_points(s: &Schematic, before: &Netlist, old: NodeId) -> Vec<Point> {
    let mut out = Vec::new();
    for e in &before.elements {
        for (i, &id) in e.nodes.iter().enumerate() {
            if id == old
                && let Some(c) = s.component(e.component)
                && let Some((_, at)) = c.pin_positions().nth(i)
                && !out.contains(&at)
            {
                out.push(at);
            }
        }
    }
    out
}

fn ground_points(s: &Schematic) -> Vec<Point> {
    s.components
        .iter()
        .filter(|c| matches!(c.kind, K::Ground))
        .map(|c| c.position)
        .collect()
}

/// Every place a new wire could join the net `node`: its pins, and the ends
/// of and points along the wires already on it. (Whether a point really is on
/// the net is settled by the check after the part is drawn.)
fn net_points(s: &Schematic, before: &Netlist, map: &NodeMap, node: NodeId) -> Vec<Point> {
    let mut out = if node.is_ground() {
        ground_points(s)
    } else {
        pin_points(s, before, node)
    };
    // `map` knows the wires the circuit had before any part was added; they
    // are the first ones in the list.
    for (w, n) in s.wires.iter().zip(&map.wires) {
        if *n != Some(node) || !(w.a.x == w.b.x || w.a.y == w.b.y) {
            continue;
        }
        let (x0, x1) = (w.a.x.min(w.b.x), w.a.x.max(w.b.x));
        let (y0, y1) = (w.a.y.min(w.b.y), w.a.y.max(w.b.y));
        for x in x0..=x1 {
            for y in y0..=y1 {
                let p = Point::new(x, y);
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// The `TARGETS` points of `mine` that are nearest to any of `other`.
fn nearest(mine: Vec<Point>, other: &[Point]) -> Vec<Point> {
    let gap = |p: &Point| {
        other
            .iter()
            .map(|q| (p.x - q.x).abs() + (p.y - q.y).abs())
            .min()
            .unwrap_or(0)
    };
    let mut mine = mine;
    mine.sort_by_key(gap);
    mine.truncate(TARGETS);
    mine
}

/// Most places a pin may be wired to, per net (those closest to the other
/// net), and most drawings checked electrically before giving up.
const TARGETS: usize = 4;
const TRIES: usize = 60;
/// How far from the targets a part may be put.
const REACH: i32 = 10;

/// Try to draw a two-pin part next to the nets it joins, with real wires.
/// Returns a note if it was drawn; `None` leaves the part for the labels.
fn try_wire(
    s: &mut Schematic,
    before: &Netlist,
    map: &NodeMap,
    nets: &HashMap<String, Net>,
    part: &NewPart,
) -> Option<String> {
    if part.kind.pins().len() != 2
        || part.nets[0].eq_ignore_ascii_case(&part.nets[1])
        || part.nets.iter().any(|n| n == UNJOINED)
    {
        return None;
    }
    let mut candidates_of: Vec<Vec<Point>> = Vec::new();
    for net in &part.nets {
        let node = if is_ground(net) {
            NodeId::GROUND
        } else {
            match nets.get(net)? {
                Net::Existing { old, .. } => *old,
                Net::New => return None,
            }
        };
        let points = net_points(s, before, map, node);
        if points.is_empty() {
            return None;
        }
        candidates_of.push(points);
    }
    let targets: Vec<Vec<Point>> = vec![
        nearest(candidates_of[0].clone(), &candidates_of[1]),
        nearest(candidates_of[1].clone(), &candidates_of[0]),
    ];

    // What the new drawing must keep clear of.
    let boxes: Vec<Area> = s
        .components
        .iter()
        .map(|c| {
            let pins: Vec<Point> = c.pin_positions().map(|(_, at)| at).collect();
            body_of(
                &if pins.is_empty() {
                    vec![c.position]
                } else {
                    pins
                },
                matches!(c.kind, K::Ground),
            )
        })
        .collect();
    let wires: Vec<Seg> = s
        .wires
        .iter()
        .map(|w| Seg { a: w.a, b: w.b })
        // A new wire may cross a bus but not lie along it.
        .chain(s.buses.iter().map(|b| Seg { a: b.a, b: b.b }))
        .filter(|w| w.horizontal() || w.vertical())
        .collect();

    let all: Vec<Point> = targets.iter().flatten().copied().collect();
    let (min_x, max_x) = (
        all.iter().map(|p| p.x).min()? - REACH,
        all.iter().map(|p| p.x).max()? + REACH,
    );
    let (min_y, max_y) = (
        all.iter().map(|p| p.y).min()? - REACH,
        all.iter().map(|p| p.y).max()? + REACH,
    );
    let pins = part.kind.pins();

    struct Candidate {
        cost: i32,
        position: Point,
        rotation: Rotation,
        wires: Vec<Seg>,
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    for rotation in [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270] {
        let o0 = rotation.apply(pins[0].offset);
        let o1 = rotation.apply(pins[1].offset);
        for px in min_x..=max_x {
            for py in min_y..=max_y {
                let p0 = Point::new(px + o0.x, py + o0.y);
                let p1 = Point::new(px + o1.x, py + o1.y);
                let body = body_of(&[p0, p1], false);
                if boxes.iter().any(|b| b.overlaps(&body))
                    || wires.iter().any(|w| body.crossed_by(w))
                {
                    continue;
                }
                let body_seg = Seg { a: p0, b: p1 };
                for t0 in &targets[0] {
                    for t1 in &targets[1] {
                        for r0 in routes(p0, *t0) {
                            for r1 in routes(p1, *t1) {
                                let new: Vec<Seg> = r0.iter().chain(&r1).copied().collect();
                                if let Some(cost) = judge(&new, &body_seg, &boxes, &wires) {
                                    candidates.push(Candidate {
                                        cost,
                                        position: Point::new(px, py),
                                        rotation,
                                        wires: new,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    candidates.sort_by_key(|c| c.cost);

    for cand in candidates.into_iter().take(TRIES) {
        let mut trial = s.clone();
        let id =
            trial.add_component_named(part.kind.clone(), part.designator.clone(), cand.position);
        if let Some(c) = trial.component_mut(id) {
            c.rotation = cand.rotation;
        }
        for w in &cand.wires {
            trial.add_wire(w.a, w.b);
        }
        library::ensure_model(&mut trial, &part.kind);
        if verify(&trial, before, std::slice::from_ref(part), nets).is_ok() {
            *s = trial;
            return Some(format!(
                "{} is drawn with wires next to the circuit.",
                part.designator
            ));
        }
    }
    None
}

/// The cost of a candidate set of wires, or `None` if it would run through
/// a part, lie along another wire, or cross itself.
fn judge(new: &[Seg], body: &Seg, boxes: &[Area], wires: &[Seg]) -> Option<i32> {
    let mut cost = 0;
    for w in new {
        cost += w.length() + 2;
        if boxes.iter().any(|b| b.crossed_by(w)) {
            return None;
        }
        if wires.iter().any(|e| collinear_overlap(w, e)) {
            return None;
        }
        cost += 6 * wires.iter().filter(|e| crosses(w, e)).count() as i32;
    }
    for (i, a) in new.iter().enumerate() {
        if collinear_overlap(a, body) || crosses(a, body) {
            return None;
        }
        for b in &new[i + 1..] {
            if collinear_overlap(a, b) || crosses(a, b) {
                return None;
            }
        }
    }
    Some(cost)
}

// ---- drawing parts in series ----

/// One part of a chain, and the pin of it nearer the start.
struct Link<'a> {
    part: &'a NewPart,
    entry: usize,
}

/// Where a chain stops.
enum End {
    Ground,
    /// At a net the circuit already has.
    Existing(NodeId),
    /// At a net other new parts join, or nothing yet: it is labelled.
    Open(String),
}

/// Two-pin parts in series, leading away from a net the circuit has.
struct Chain<'a> {
    start: NodeId,
    links: Vec<Link<'a>>,
    end: End,
}

/// The chains among the `left` parts. A net joins two links when nothing but
/// those two of all the new `parts` is on it.
fn chains<'a>(
    nets: &HashMap<String, Net>,
    parts: &'a [NewPart],
    left: &[&'a NewPart],
) -> Vec<Chain<'a>> {
    let fits = |p: &NewPart| {
        p.kind.pins().len() == 2 && p.nets[0] != p.nets[1] && p.nets.iter().all(|n| n != UNJOINED)
    };
    let mut used: Vec<&str> = Vec::new();
    let mut found = Vec::new();
    for &first in left {
        if !fits(first) || used.contains(&first.designator.as_str()) {
            continue;
        }
        let from = first
            .nets
            .iter()
            .enumerate()
            .find_map(|(pin, net)| match nets.get(net) {
                Some(Net::Existing { old, .. }) if !old.is_ground() => Some((pin, *old)),
                _ => None,
            });
        let Some((entry, start)) = from else { continue };
        used.push(&first.designator);
        let mut links = vec![Link { part: first, entry }];
        let end = loop {
            let last = &links[links.len() - 1];
            let net = &last.part.nets[1 - last.entry];
            if is_ground(net) {
                break End::Ground;
            }
            if let Some(Net::Existing { old, .. }) = nets.get(net) {
                break End::Existing(*old);
            }
            let on: Vec<&NewPart> = parts.iter().filter(|p| p.nets.contains(net)).collect();
            let next = left.iter().copied().find(|p| {
                fits(p) && !used.contains(&p.designator.as_str()) && p.nets.contains(net)
            });
            match next {
                Some(next) if on.len() == 2 => {
                    used.push(&next.designator);
                    let entry = usize::from(next.nets[0] != *net);
                    links.push(Link { part: next, entry });
                }
                _ => break End::Open(net.clone()),
            }
        };
        found.push(Chain { start, links, end });
    }
    found
}

/// A chain laid out in one particular way.
struct Run {
    cost: i32,
    parts: Vec<(Point, Rotation)>,
    wires: Vec<Seg>,
    ground: Option<(Point, Rotation)>,
    label: Option<Point>,
}

/// The space the text of a label takes.
fn label_area(at: Point, name: &str) -> Area {
    Area {
        x0: at.x,
        x1: at.x + 1 + name.len() as i32 / 2,
        y0: at.y - 2,
        y1: at.y,
    }
}

fn step(from: Point, along: Point, far: i32) -> Point {
    Point::new(from.x + along.x * far, from.y + along.y * far)
}

/// The room a ground symbol takes, hanging whichever way it is turned.
fn ground_area(at: Point, rotation: Rotation) -> Area {
    let way = rotation.apply(Point::new(0, 3));
    let side = rotation.apply(Point::new(1, 0));
    let corners = [
        Point::new(at.x + side.x, at.y + side.y),
        Point::new(at.x - side.x + way.x, at.y - side.y + way.y),
    ];
    Area {
        x0: corners[0].x.min(corners[1].x),
        x1: corners[0].x.max(corners[1].x),
        y0: corners[0].y.min(corners[1].y),
        y1: corners[0].y.max(corners[1].y),
    }
}

/// Lay `chain` out in a straight line from the pin at `anchor`, in the
/// direction `along`, for `lead` before its first part. If `aside` is not
/// nothing, the wire first runs `turn` that way, then steps that far to one
/// side. Gives each way of finishing it, if there is any.
fn lay_out(
    chain: &Chain,
    anchor: Point,
    along: Point,
    (turn, aside, lead): (i32, i32, i32),
    targets: &[Point],
) -> Vec<Run> {
    let mut wires = Vec::new();
    let mut at = anchor;
    if aside != 0 {
        let across = Point::new(-along.y, along.x);
        let corner = step(at, along, turn);
        let turned = step(corner, across, aside);
        wires.push(Seg { a: at, b: corner });
        wires.push(Seg {
            a: corner,
            b: turned,
        });
        at = turned;
    }
    let mut cursor = step(at, along, lead);
    wires.push(Seg { a: at, b: cursor });

    let mut parts = Vec::new();
    for (i, link) in chain.links.iter().enumerate() {
        if i > 0 {
            let next = step(cursor, along, STUB);
            wires.push(Seg { a: cursor, b: next });
            cursor = next;
        }
        let pins = link.part.kind.pins();
        let (inward, outer) = (pins[link.entry].offset, pins[1 - link.entry].offset);
        let turned = [Rotation::R0, Rotation::R90, Rotation::R180, Rotation::R270]
            .into_iter()
            .find(|r| {
                let span = r.apply(Point::new(outer.x - inward.x, outer.y - inward.y));
                (span.x.signum(), span.y.signum()) == (along.x, along.y)
            });
        let Some(rotation) = turned else {
            return Vec::new();
        };
        let offset = rotation.apply(inward);
        let position = Point::new(cursor.x - offset.x, cursor.y - offset.y);
        let leaving = rotation.apply(outer);
        cursor = Point::new(position.x + leaving.x, position.y + leaving.y);
        parts.push((position, rotation));
    }

    let run = |wires: Vec<Seg>, ground, label| Run {
        cost: 0,
        parts: parts.clone(),
        wires,
        ground,
        label,
    };
    let beyond = step(cursor, along, STUB);
    wires.push(Seg {
        a: cursor,
        b: beyond,
    });
    match &chain.end {
        End::Ground => {
            // Straight on, the symbol turned to suit; or, from a level
            // chain, turned down to a symbol hanging the usual way.
            let straight = (Some((beyond, ground_rotation(along))), wires.clone());
            if along.y != 0 {
                vec![run(straight.1, straight.0, None)]
            } else {
                let below = Point::new(beyond.x, beyond.y + STUB);
                wires.push(Seg {
                    a: beyond,
                    b: below,
                });
                let mut sideways = run(straight.1, straight.0, None);
                sideways.cost = 6;
                vec![run(wires, Some((below, Rotation::R0)), None), sideways]
            }
        }
        End::Open(name) => {
            // A name reads to the right of its point: going left, the wire
            // is longer so that the name ends before the part.
            let at = if along.x < 0 {
                let at = step(beyond, along, (name.len() as i32 + 1) / 2);
                wires.push(Seg { a: beyond, b: at });
                at
            } else {
                beyond
            };
            vec![run(wires, None, Some(at))]
        }
        End::Existing(_) => targets
            .iter()
            .flat_map(|&t| routes(beyond, t))
            .map(|route| {
                let mut all = wires.clone();
                all.extend(route);
                run(all, None, None)
            })
            .collect(),
    }
}

/// True if `p` is on the wire, its ends included.
fn on(w: &Seg, p: Point) -> bool {
    let ((x0, x1), (y0, y1)) = (w.x_range(), w.y_range());
    (w.horizontal() || w.vertical()) && x0 <= p.x && p.x <= x1 && y0 <= p.y && p.y <= y1
}

/// What a chain drawn with wires must keep clear of.
struct Around {
    /// Parts and the text of labels.
    boxes: Vec<Area>,
    wires: Vec<Seg>,
    /// The way out from each pin, best left free for what may join it later.
    ways_out: Vec<(Point, Seg)>,
    /// Anything a new wire passes over or ends on joins it.
    joints: Vec<Point>,
}

impl Around {
    fn of(s: &Schematic) -> Self {
        let mut boxes: Vec<Area> = s
            .components
            .iter()
            .map(|c| {
                let pins: Vec<Point> = c.pin_positions().map(|(_, at)| at).collect();
                if matches!(c.kind, K::Ground) {
                    ground_area(c.position, c.rotation)
                } else {
                    body_of(&pins, false)
                }
            })
            .collect();
        boxes.extend(s.labels.iter().map(|l| label_area(l.position, &l.name)));
        let wires = s
            .wires
            .iter()
            .map(|w| Seg { a: w.a, b: w.b })
            // A new wire may cross a bus but not lie along it.
            .chain(s.buses.iter().map(|b| Seg { a: b.a, b: b.b }))
            .filter(|w| w.horizontal() || w.vertical())
            .collect();
        let ways_out = s
            .components
            .iter()
            .flat_map(|c| {
                c.pin_positions()
                    .map(|(def, at)| {
                        let away = pin_direction(c, def.offset);
                        let way = Seg {
                            a: step(at, away, 1),
                            b: step(at, away, 3 * STUB),
                        };
                        (at, way)
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        Self {
            boxes,
            wires,
            ways_out,
            joints: points_of(s).collect(),
        }
    }

    /// Whether `run`, a way of drawing `chain` from the pin at `anchor`,
    /// keeps clear: if so, its cost for length, crossings and pins it gets in
    /// the way of is added, and the space of each of its parts returned.
    /// It may end on any of `targets`.
    fn admit(
        &self,
        run: &mut Run,
        chain: &Chain,
        anchor: Point,
        targets: &[Point],
    ) -> Option<Vec<Area>> {
        // Room for each part and the text beside it.
        let mut bodies: Vec<Area> = Vec::new();
        for (link, &(position, rotation)) in chain.links.iter().zip(&run.parts) {
            let ends: Vec<Point> = link
                .part
                .kind
                .pins()
                .iter()
                .map(|p| {
                    let o = rotation.apply(p.offset);
                    Point::new(position.x + o.x, position.y + o.y)
                })
                .collect();
            let body = body_of(&ends, false);
            let roomy = Area {
                y0: body.y0 - 1,
                y1: body.y1 + 1,
                ..body
            };
            if self.boxes.iter().any(|b| b.overlaps(&roomy))
                || self.wires.iter().any(|w| roomy.crossed_by(w))
            {
                return None;
            }
            bodies.push(body);
        }
        if let Some((at, rotation)) = run.ground {
            let area = ground_area(at, rotation);
            if self.boxes.iter().any(|b| b.overlaps(&area))
                || self.wires.iter().any(|w| area.crossed_by(w))
            {
                return None;
            }
        }
        if let (Some(at), End::Open(name)) = (run.label, &chain.end) {
            let area = label_area(at, name);
            if self.boxes.iter().chain(&bodies).any(|b| b.overlaps(&area)) {
                return None;
            }
        }
        run.wires.retain(|w| w.a != w.b);
        // It may only touch the circuit where it starts, and where it ends if
        // it ends there.
        let meant = |p: Point| p == anchor || targets.contains(&p);
        let new_ends = run.wires.iter().flat_map(|w| [w.a, w.b]);
        let ground = run.ground.map(|g| g.0);
        if self
            .joints
            .iter()
            .any(|&p| !meant(p) && run.wires.iter().any(|w| on(w, p)))
            || new_ends
                .chain(ground)
                .any(|p| !meant(p) && self.wires.iter().any(|w| on(w, p)))
        {
            return None;
        }
        for w in &run.wires {
            if self.boxes.iter().chain(&bodies).any(|b| b.crossed_by(w))
                || self.wires.iter().any(|e| collinear_overlap(w, e))
            {
                return None;
            }
            let crossings = self.wires.iter().filter(|e| crosses(w, e)).count();
            run.cost += w.length() + 2 + 6 * crossings as i32;
        }
        let blocked = self
            .ways_out
            .iter()
            .filter(|(pin, way)| {
                *pin != anchor && run.wires.iter().any(|w| collinear_overlap(w, way))
            })
            .count();
        run.cost += 20 * blocked as i32;
        Some(bodies)
    }
}

/// Draw `chain` the way `run` lays it out.
fn put(s: &mut Schematic, chain: &Chain, run: &Run) {
    for (link, &(position, rotation)) in chain.links.iter().zip(&run.parts) {
        let part = link.part;
        let id = s.add_component_named(part.kind.clone(), part.designator.clone(), position);
        if let Some(c) = s.component_mut(id) {
            c.rotation = rotation;
        }
        library::ensure_model(s, &part.kind);
    }
    for w in &run.wires {
        s.add_wire(w.a, w.b);
    }
    if let Some((at, rotation)) = run.ground {
        let id = s.add_component(K::Ground, at);
        if let Some(c) = s.component_mut(id) {
            c.rotation = rotation;
        }
    }
    if let (Some(at), End::Open(name)) = (run.label, &chain.end) {
        s.add_label(name.clone(), at);
    }
}

/// Draw `chain` with wires beside a pin on the net it starts from: the
/// shortest, straightest way that keeps clear of what is drawn and passes
/// the check. `None` leaves its parts for the labels.
fn draw_chain(
    s: &mut Schematic,
    before: &Netlist,
    map: &NodeMap,
    nets: &HashMap<String, Net>,
    chain: &Chain,
) -> Option<String> {
    // The pins it could start from, and which way each one points.
    let anchors: Vec<(Point, Point)> = before
        .elements
        .iter()
        .flat_map(|e| {
            let c = s.component(e.component);
            let pins = c.into_iter().flat_map(|c| {
                c.pin_positions()
                    .map(|(def, at)| (at, pin_direction(c, def.offset)))
                    .collect::<Vec<_>>()
            });
            pins.zip(&e.nodes)
                .filter(|(_, node)| **node == chain.start)
                .map(|(pin, _)| pin)
                .collect::<Vec<_>>()
        })
        .take(TARGETS)
        .collect();
    let targets = match chain.end {
        End::Existing(node) => {
            let from: Vec<Point> = anchors.iter().map(|a| a.0).collect();
            nearest(net_points(s, before, map, node), &from)
        }
        _ => Vec::new(),
    };

    let around = Around::of(s);

    let [right, down] = [Point::new(1, 0), Point::new(0, 1)];
    let [left, up] = [Point::new(-1, 0), Point::new(0, -1)];
    let mut runs = Vec::new();
    for &(anchor, outward) in &anchors {
        for along in [outward, right, down, left, up] {
            // How far out the wire turns, how far it steps aside, and how
            // far it runs on to the first part.
            let ways = (-24..=24).step_by(2).flat_map(|aside| {
                let turns = if aside == 0 { STUB } else { 6 * STUB };
                (1..=turns).map(move |turn| (turn, aside))
            });
            for (turn, aside) in ways {
                for lead in (STUB..=24).step_by(2) {
                    'run: for mut run in
                        lay_out(chain, anchor, along, (turn, aside, lead), &targets)
                    {
                        if around.admit(&mut run, chain, anchor, &targets).is_none() {
                            continue 'run;
                        }
                        // The way the pin points is the natural one, and
                        // upwards the least.
                        if along != outward {
                            run.cost += if along == up { 30 } else { 16 };
                        }
                        run.cost += aside.abs() + turn;
                        runs.push(run);
                    }
                }
            }
        }
    }
    runs.sort_by_key(|r| r.cost);

    let drawn: Vec<NewPart> = chain.links.iter().map(|l| l.part.clone()).collect();
    for run in runs.into_iter().take(TRIES) {
        let mut trial = s.clone();
        put(&mut trial, chain, &run);
        if verify(&trial, before, &drawn, nets).is_ok() {
            *s = trial;
            let names: Vec<&str> = drawn.iter().map(|p| p.designator.as_str()).collect();
            return Some(format!(
                "{} drawn with wires next to the circuit.",
                names.join(", ")
            ));
        }
    }
    None
}

// ---- drawing a part with several pins ----

/// The nets of the new parts as they stand once some have been drawn: `before`
/// and `nets` are from before any was, `now` from the drawing as it is.
fn as_drawn(before: &Netlist, now: &Netlist, nets: &HashMap<String, Net>) -> HashMap<String, Net> {
    nets.iter()
        .map(|(key, net)| {
            let seen = match net {
                // Automatic names are given afresh: find the net by a pin.
                Net::Existing {
                    old,
                    name,
                    labelled,
                } => before
                    .elements
                    .iter()
                    .find_map(|e| {
                        let pin = e.nodes.iter().position(|n| n == old)?;
                        now.element(&e.designator)?.nodes.get(pin).copied()
                    })
                    .map(|old| Net::Existing {
                        old,
                        name: name.clone(),
                        labelled: *labelled,
                    }),
                // A new part has put this one on the drawing, by its name.
                Net::New => now.node_by_name(key).map(|old| Net::Existing {
                    old,
                    name: key.clone(),
                    labelled: true,
                }),
            };
            (key.clone(), seen.unwrap_or_else(|| net.clone()))
        })
        .collect()
}

/// What one pin of a part with several pins is to be given.
enum Lead {
    /// Nothing: the pin is not used.
    Open,
    /// A ground symbol of its own.
    Ground,
    /// A net on the drawing: wires to one of these places on it. A net that
    /// has a name may be joined by that name where a wire would be long.
    Wire {
        targets: Vec<Point>,
        name: Option<String>,
    },
    /// A net nothing drawn is on yet: a short wire to its name.
    Name(String),
}

/// One way round to place a part: its pins and the way each points, from its
/// position.
struct Turn {
    rotation: Rotation,
    mirrored: bool,
    pins: Vec<(Point, Point)>,
    cost: i32,
}

/// What is drawn for one pin.
#[derive(Default)]
struct Drawn {
    cost: i32,
    wires: Vec<Seg>,
    ground: Option<(Point, Rotation)>,
    label: Option<(String, Point)>,
}

/// What the new drawing must keep clear of.
struct Taken {
    boxes: Vec<Area>,
    /// The sides of the parts with several pins: a wire along one would look
    /// to go through the part.
    sides: Vec<Seg>,
    wires: Vec<Seg>,
    /// Anything a new wire passes over or ends on joins it.
    joints: Vec<Point>,
}

/// Places tried for a part, those that would need the least wire.
const PLACES: usize = 300;
/// How much dearer than the cheapest drawing found a place may promise to be
/// and still be tried, for when the cheapest fails the check.
const SPARE: i32 = 20;
/// What joining a named net by its name costs, against the length of a wire.
const BY_NAME: i32 = 30;

fn sides(a: &Area) -> [Seg; 4] {
    let [nw, ne, sw, se] = [
        Point::new(a.x0, a.y0),
        Point::new(a.x1, a.y0),
        Point::new(a.x0, a.y1),
        Point::new(a.x1, a.y1),
    ];
    [(nw, ne), (sw, se), (nw, sw), (ne, se)].map(|(a, b)| Seg { a, b })
}

fn distance(a: Point, b: Point) -> i32 {
    (a.x - b.x).abs() + (a.y - b.y).abs()
}

/// Ways to run a wire from pin `p`, which points `out`, to `t`: straight or
/// with one corner, after leading out first, with the middle section set
/// between the two, or round past one side of the part.
fn ways(p: Point, out: Point, t: Point) -> Vec<Vec<Seg>> {
    let mut all = routes(p, t);
    for lead in [STUB, 2 * STUB, 4 * STUB] {
        let from = step(p, out, lead);
        for rest in routes(from, t) {
            let mut way = vec![Seg { a: p, b: from }];
            way.extend(rest);
            all.push(way);
        }
    }
    if p.x != t.x && p.y != t.y {
        let (a, b) = if out.y == 0 {
            let x = (p.x + t.x) / 2;
            (Point::new(x, p.y), Point::new(x, t.y))
        } else {
            let y = (p.y + t.y) / 2;
            (Point::new(p.x, y), Point::new(t.x, y))
        };
        all.push(vec![Seg { a: p, b: a }, Seg { a, b }, Seg { a: b, b: t }]);
    }
    // Round the part: out, past it to one side, along and in.
    for lead in [STUB, 2 * STUB] {
        let from = step(p, out, lead);
        let across = Point::new(out.y.abs(), out.x.abs());
        for aside in [-8, -6, -4, 4, 6, 8] {
            let a = step(from, across, aside);
            let b = if out.y == 0 {
                Point::new(t.x, a.y)
            } else {
                Point::new(a.x, t.y)
            };
            all.push(vec![
                Seg { a: p, b: from },
                Seg { a: from, b: a },
                Seg { a, b },
                Seg { a: b, b: t },
            ]);
        }
    }
    for way in &mut all {
        way.retain(|w| w.a != w.b);
    }
    all
}

/// Every way to wire the pin to one of `targets`.
fn wired(pin: Point, out: Point, targets: &[Point]) -> Vec<Drawn> {
    targets
        .iter()
        .flat_map(|&t| ways(pin, out, t))
        .map(|wires| Drawn {
            wires,
            ..Drawn::default()
        })
        .collect()
}

/// The short ways to end a pin that is not wired to the circuit: a ground
/// symbol, or the net's name.
fn endings(p: Point, out: Point, name: Option<&str>) -> Vec<Drawn> {
    let mut found = Vec::new();
    for lead in [STUB, 2 * STUB, 3 * STUB] {
        let end = step(p, out, lead);
        let lead_wire = Seg { a: p, b: end };
        match name {
            Some(name) => {
                let mut wires = vec![lead_wire];
                // A name reads to the right of its point: going left, the
                // wire is longer so that the name ends before the part.
                let at = if out.x < 0 {
                    let at = step(end, out, (name.len() as i32 + 1) / 2);
                    wires.push(Seg { a: end, b: at });
                    at
                } else {
                    end
                };
                found.push(Drawn {
                    cost: lead,
                    wires,
                    ground: None,
                    label: Some((name.to_string(), at)),
                });
            }
            None => {
                // The symbol hangs the usual way if it can.
                if out.y == 0 {
                    let below = Point::new(end.x, end.y + STUB);
                    found.push(Drawn {
                        cost: lead,
                        wires: vec![lead_wire, Seg { a: end, b: below }],
                        ground: Some((below, Rotation::R0)),
                        label: None,
                    });
                }
                found.push(Drawn {
                    cost: lead + if out.y > 0 { 0 } else { 8 },
                    wires: vec![lead_wire],
                    ground: Some((end, ground_rotation(out))),
                    label: None,
                });
            }
        }
    }
    found
}

/// The cost of drawing `drawn` for a pin at `pin`, or `None` if it would run
/// through something or join what it should not. `own` are the places it is
/// meant to reach.
fn fits(drawn: &Drawn, pin: Point, own: &[Point], taken: &Taken) -> Option<i32> {
    let meant = |p: Point| p == pin || own.contains(&p);
    let mut cost = drawn.cost;
    if let Some((at, rotation)) = drawn.ground {
        let area = ground_area(at, rotation);
        if taken.boxes.iter().any(|b| b.overlaps(&area))
            || taken.wires.iter().any(|w| area.crossed_by(w) || on(w, at))
            || taken.joints.contains(&at)
        {
            return None;
        }
    }
    if let Some((name, at)) = &drawn.label {
        let area = label_area(*at, name);
        if taken.boxes.iter().any(|b| b.overlaps(&area))
            || taken.wires.iter().any(|w| on(w, *at))
            || taken.joints.contains(at)
        {
            return None;
        }
    }
    for w in &drawn.wires {
        if taken.boxes.iter().any(|b| b.crossed_by(w))
            || taken.sides.iter().any(|e| collinear_overlap(w, e))
            || taken.wires.iter().any(|e| collinear_overlap(w, e))
            || taken.joints.iter().any(|&p| !meant(p) && on(w, p))
            || [w.a, w.b]
                .into_iter()
                .any(|p| !meant(p) && taken.wires.iter().any(|e| on(e, p)))
        {
            return None;
        }
        let crossings = taken.wires.iter().filter(|e| crosses(w, e)).count();
        cost += w.length() + 2 + 6 * crossings as i32;
    }
    for (i, a) in drawn.wires.iter().enumerate() {
        for b in &drawn.wires[i + 1..] {
            if collinear_overlap(a, b) || crosses(a, b) {
                return None;
            }
        }
    }
    Some(cost)
}

/// What is there already, for a new wire to keep clear of.
fn taken_by(s: &Schematic) -> Taken {
    let mut taken = Taken {
        boxes: s
            .components
            .iter()
            .map(|c| {
                let pins: Vec<Point> = c.pin_positions().map(|(_, at)| at).collect();
                if matches!(c.kind, K::Ground) {
                    ground_area(c.position, c.rotation)
                } else {
                    body_of(&pins, false)
                }
            })
            .collect(),
        sides: s
            .components
            .iter()
            .filter(|c| c.kind.pins().len() > 2)
            .flat_map(|c| {
                let pins: Vec<Point> = c.pin_positions().map(|(_, at)| at).collect();
                sides(&body_of(&pins, false))
            })
            .collect(),
        wires: s
            .wires
            .iter()
            .map(|w| Seg { a: w.a, b: w.b })
            // A new wire may cross a bus but not lie along it.
            .chain(s.buses.iter().map(|b| Seg { a: b.a, b: b.b }))
            .filter(|w| w.horizontal() || w.vertical())
            .collect(),
        joints: points_of(s).collect(),
    };
    taken
        .boxes
        .extend(s.labels.iter().map(|l| label_area(l.position, &l.name)));
    taken
}

/// Try to draw a part of three to [`MANY_PINS`] pins next to the nets it
/// joins, with wires. Returns a note if it was drawn; `None` leaves the part
/// for the labels.
fn try_wire_many(
    s: &mut Schematic,
    now: &Netlist,
    map: &NodeMap,
    nets: &HashMap<String, Net>,
    part: &NewPart,
) -> Option<String> {
    let count = part.kind.pins().len();
    if !(3..=MANY_PINS).contains(&count) {
        return None;
    }

    // What each pin wants.
    let mut points: Vec<Vec<Point>> = Vec::new();
    for net in &part.nets {
        points.push(match nets.get(net) {
            Some(Net::Existing { old, .. }) => net_points(s, now, map, *old),
            _ => Vec::new(),
        });
    }
    // Without a net of the circuit to go by there is nowhere to put it.
    if points.iter().all(Vec::is_empty) {
        return None;
    }
    let leads: Vec<Lead> = part
        .nets
        .iter()
        .enumerate()
        .map(|(pin, net)| {
            if net == UNJOINED {
                Lead::Open
            } else if is_ground(net) {
                Lead::Ground
            } else if let Some(Net::Existing { name, labelled, .. }) = nets.get(net)
                && !points[pin].is_empty()
            {
                let others: Vec<Point> = points
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| part.nets[*other] != *net)
                    .flat_map(|(_, p)| p.iter().copied())
                    .collect();
                Lead::Wire {
                    targets: nearest(points[pin].clone(), &others),
                    name: labelled.then(|| name.clone()),
                }
            } else {
                Lead::Name(net.clone())
            }
        })
        .collect();

    let mut taken = taken_by(s);

    // The ways round it can go.
    let mut turns: Vec<Turn> = Vec::new();
    for mirrored in [false, true] {
        for rotation in [Rotation::R0, Rotation::R90, Rotation::R270, Rotation::R180] {
            let mut probe = Schematic::new();
            let id = probe.add_component_named(
                part.kind.clone(),
                part.designator.clone(),
                Point::new(0, 0),
            );
            let c = probe.component_mut(id)?;
            c.rotation = rotation;
            c.mirrored = mirrored;
            let pins: Vec<(Point, Point)> = c
                .pin_positions()
                .map(|(def, at)| (at, pin_direction(c, def.offset)))
                .collect();
            let turned = match rotation {
                Rotation::R0 => 0,
                Rotation::R180 => 12,
                _ => 8,
            };
            turns.push(Turn {
                rotation,
                mirrored,
                pins,
                cost: turned + if mirrored { 4 } else { 0 },
            });
        }
    }

    // Where it could go, the places needing the least wire first.
    let all: Vec<Point> = leads
        .iter()
        .filter_map(|l| match l {
            Lead::Wire { targets, .. } => Some(targets.iter().copied()),
            _ => None,
        })
        .flatten()
        .collect();
    let (min_x, max_x) = (
        all.iter().map(|p| p.x).min()? - 2 * REACH,
        all.iter().map(|p| p.x).max()? + 2 * REACH,
    );
    let (min_y, max_y) = (
        all.iter().map(|p| p.y).min()? - 2 * REACH,
        all.iter().map(|p| p.y).max()? + 2 * REACH,
    );
    let mut places: Vec<(i32, usize, Point)> = Vec::new();
    for (n, turn) in turns.iter().enumerate() {
        for x in min_x..=max_x {
            for y in min_y..=max_y {
                let mut least = turn.cost;
                for (lead, (offset, _)) in leads.iter().zip(&turn.pins) {
                    let Lead::Wire { targets, name } = lead else {
                        continue;
                    };
                    let pin = Point::new(x + offset.x, y + offset.y);
                    let near = targets.iter().map(|&t| distance(pin, t)).min().unwrap_or(0);
                    least += match name {
                        Some(_) => near.min(BY_NAME),
                        None => near,
                    };
                }
                places.push((least, n, Point::new(x, y)));
            }
        }
    }
    places.sort_by_key(|&(least, n, p)| (least, n, p.y, p.x));

    struct Candidate {
        cost: i32,
        turn: usize,
        position: Point,
        drawn: Vec<Drawn>,
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    let mut looked = 0;
    let mut cheapest = i32::MAX;
    'place: for (least, n, position) in places {
        // A drawing costs no less than the wire it needs, so from here on
        // none can be much better than the best found.
        if least > cheapest.saturating_add(SPARE) {
            break;
        }
        let turn = &turns[n];
        let at: Vec<(Point, Point)> = turn
            .pins
            .iter()
            .map(|&(o, out)| (Point::new(position.x + o.x, position.y + o.y), out))
            .collect();
        let pins: Vec<Point> = at.iter().map(|a| a.0).collect();
        let body = body_of(&pins, false);
        let roomy = Area {
            x0: body.x0 - 2,
            x1: body.x1 + 2,
            y0: body.y0 - 2,
            y1: body.y1 + 2,
        };
        if taken.boxes.iter().any(|b| b.overlaps(&roomy))
            || taken.wires.iter().any(|w| roomy.crossed_by(w))
            || taken.joints.iter().any(|p| pins.contains(p))
        {
            continue;
        }
        looked += 1;
        if looked > PLACES {
            break;
        }

        // Pin by pin, each keeping clear of the ones before it.
        let before = (taken.boxes.len(), taken.wires.len(), taken.joints.len());
        let walls = taken.sides.len();
        taken.sides.extend(sides(&body));
        taken.boxes.push(body);
        taken.joints.extend(&pins);
        let mut cost = turn.cost;
        let mut drawn: Vec<Drawn> = Vec::new();
        let mut order: Vec<usize> = (0..count).collect();
        // Wires to the circuit first, the shortest first.
        order.sort_by_key(|&i| match &leads[i] {
            Lead::Wire { targets, .. } => (0, targets.iter().map(|&t| distance(at[i].0, t)).min()),
            Lead::Ground => (1, None),
            _ => (2, None),
        });
        let mut all_drawn = true;
        // Where the pins already seen to have put each net.
        let mut reached: HashMap<&str, Vec<Point>> = HashMap::new();
        for i in order {
            let (pin, out) = at[i];
            let (mut options, mut own): (Vec<Drawn>, Vec<Point>) = match &leads[i] {
                Lead::Open => continue,
                Lead::Ground => (endings(pin, out, None), Vec::new()),
                Lead::Name(name) => (endings(pin, out, Some(name)), Vec::new()),
                Lead::Wire { targets, name } => {
                    let mut options = wired(pin, out, targets);
                    if let Some(name) = name {
                        options.extend(endings(pin, out, Some(name)).into_iter().map(|mut d| {
                            d.cost += BY_NAME;
                            d
                        }));
                    }
                    (options, targets.clone())
                }
            };
            // A pin of the same net as one before it may be wired to that.
            if let Some(places) = reached.get(part.nets[i].as_str())
                && !matches!(leads[i], Lead::Ground)
            {
                if matches!(leads[i], Lead::Name(_)) {
                    for d in &mut options {
                        d.cost += BY_NAME;
                    }
                }
                options.extend(wired(pin, out, places));
                own.extend(places);
            }
            let best = options
                .into_iter()
                .filter_map(|d| Some((fits(&d, pin, &own, &taken)?, d)))
                .min_by_key(|(c, _)| *c);
            let Some((c, d)) = best else {
                all_drawn = false;
                break;
            };
            cost += c;
            taken.wires.extend(&d.wires);
            taken.joints.extend(d.wires.iter().flat_map(|w| [w.a, w.b]));
            if let Some((at, rotation)) = d.ground {
                taken.boxes.push(ground_area(at, rotation));
            }
            if let Some((name, at)) = &d.label {
                taken.boxes.push(label_area(*at, name));
            }
            reached
                .entry(part.nets[i].as_str())
                .or_default()
                .extend(d.wires.iter().map(|w| w.b));
            drawn.push(d);
        }
        taken.sides.truncate(walls);
        taken.boxes.truncate(before.0);
        taken.wires.truncate(before.1);
        taken.joints.truncate(before.2);
        if !all_drawn {
            continue 'place;
        }
        cheapest = cheapest.min(cost);
        candidates.push(Candidate {
            cost,
            turn: n,
            position,
            drawn,
        });
    }
    candidates.sort_by_key(|c| c.cost);

    for cand in candidates.into_iter().take(TRIES) {
        let turn = &turns[cand.turn];
        let mut trial = s.clone();
        let id =
            trial.add_component_named(part.kind.clone(), part.designator.clone(), cand.position);
        if let Some(c) = trial.component_mut(id) {
            c.rotation = turn.rotation;
            c.mirrored = turn.mirrored;
        }
        let mut names: Vec<&str> = Vec::new();
        for d in &cand.drawn {
            for w in &d.wires {
                trial.add_wire(w.a, w.b);
            }
            if let Some((at, rotation)) = d.ground {
                let id = trial.add_component(K::Ground, at);
                if let Some(c) = trial.component_mut(id) {
                    c.rotation = rotation;
                }
            }
            if let Some((name, at)) = &d.label {
                trial.add_label(name.clone(), *at);
                // A new net is only given its name here: nothing is joined
                // by it yet.
                if matches!(nets.get(name), Some(Net::Existing { .. }))
                    && !names.contains(&name.as_str())
                {
                    names.push(name);
                }
            }
        }
        library::ensure_model(&mut trial, &part.kind);
        if verify(&trial, now, std::slice::from_ref(part), nets).is_ok() {
            *s = trial;
            let by_name = if names.is_empty() {
                String::new()
            } else {
                format!(" (joined by name: {})", names.join(", "))
            };
            return Some(format!(
                "{} is drawn with wires next to the circuit{by_name}.",
                part.designator
            ));
        }
    }
    None
}

/// Check the result: each new pin is on the net asked for, and no nets that
/// were separate have been joined (or one split) by the new drawing.
fn verify(
    s: &Schematic,
    before: &Netlist,
    parts: &[NewPart],
    nets: &HashMap<String, Net>,
) -> Result<(), String> {
    let after = build_netlist(s);
    // Where each of the circuit's old nets is now.
    let mut forward: HashMap<NodeId, NodeId> = HashMap::new();
    let mut backward: HashMap<NodeId, NodeId> = HashMap::new();
    for old in &before.elements {
        let Some(new) = after.element(&old.designator) else {
            continue;
        };
        for (&a, &b) in old.nodes.iter().zip(&new.nodes) {
            // Ground counts as a net of the circuit even before anything
            // in it is grounded.
            if a.is_ground() != b.is_ground()
                || forward.insert(a, b).is_some_and(|prev| prev != b)
                || backward.insert(b, a).is_some_and(|prev| prev != a)
            {
                return Err(
                    "Placing the new parts would have joined or split nets of the \
                            existing circuit; nothing was changed."
                        .into(),
                );
            }
        }
    }
    // Where each net only the new parts have has been found.
    let mut new_nodes: HashMap<&str, NodeId> = HashMap::new();
    for p in parts {
        let Some(e) = after.element(&p.designator) else {
            return Err(format!("{} did not appear in the circuit.", p.designator));
        };
        for (net, &node) in p.nets.iter().zip(&e.nodes) {
            if net == UNJOINED {
                let pins = after.elements.iter().flat_map(|e| &e.nodes);
                let alone = !node.is_ground()
                    && !after.nodes[node.0].labelled
                    && pins.filter(|&&n| n == node).count() == 1;
                if !alone {
                    return Err(format!(
                        "An unused pin of {} would be joined to something; nothing was \
                         changed.",
                        p.designator
                    ));
                }
                continue;
            }
            let wanted = if is_ground(net) {
                Some(NodeId::GROUND)
            } else {
                match nets.get(net) {
                    Some(Net::Existing { old, .. }) => forward.get(old).copied(),
                    // By its label, or if it is only wires, wherever its
                    // first pin is; either way a net of its own.
                    _ => {
                        let at = after.node_by_name(net).unwrap_or_else(|| {
                            new_nodes.get(net.as_str()).copied().unwrap_or(node)
                        });
                        let shared = at.is_ground()
                            || backward.contains_key(&at)
                            || new_nodes.iter().any(|(&n, &v)| v == at && n != net);
                        new_nodes.insert(net, at);
                        (!shared).then_some(at)
                    }
                }
            };
            if wanted != Some(node) {
                return Err(format!(
                    "{} would not end up on net {net}; nothing was changed.",
                    p.designator
                ));
            }
        }
    }
    Ok(())
}

/// Try adding `parts` to a copy of `s`; the notes if it would work.
pub(crate) fn check_add(s: &Schematic, parts: &[NewPart]) -> Result<Vec<String>, String> {
    add_parts(&mut s.clone(), parts)
}

/// What each pin of a new part joins, for the card.
pub(crate) fn connections(part: &NewPart) -> String {
    if part.nets.iter().all(|n| n != UNJOINED) {
        return part.nets.join(", ");
    }
    let used: Vec<String> = part
        .kind
        .pins()
        .iter()
        .zip(&part.nets)
        .filter(|(_, net)| *net != UNJOINED)
        .map(|(pin, net)| format!("{} {net}", pin.name))
        .collect();
    used.join(", ")
}

/// What a part is, for the card.
pub(crate) fn describe(s: &Schematic, designator: &str) -> Option<String> {
    let c = find(s, designator)?;
    let what = match &c.kind {
        K::Resistor { resistance } => format!("resistor {}", format_value(*resistance, "Ω")),
        K::Capacitor { capacitance, .. } => {
            format!("capacitor {}", format_value(*capacitance, "F"))
        }
        K::Inductor { inductance, .. } => format!("inductor {}", format_value(*inductance, "H")),
        K::Diode { model } => format!("diode {model}"),
        K::Bjt { model, .. } => format!("transistor {model}"),
        K::Mosfet { model, .. } => format!("MOSFET {model}"),
        K::Jfet { model, .. } => format!("JFET {model}"),
        K::VoltageSource { .. } => "voltage source".to_string(),
        K::CurrentSource { .. } => "current source".to_string(),
        K::Switch { .. } => "switch".to_string(),
        K::Potentiometer { resistance, .. } => {
            format!("potentiometer {}", format_value(*resistance, "Ω"))
        }
        kind @ K::Transformer { .. } => transformer_summary(kind),
        other => crate::properties::kind_name(other).to_string(),
    };
    Some(format!("{} ({what})", c.designator))
}

fn find<'a>(s: &'a Schematic, designator: &str) -> Option<&'a dunbrec_core::Component> {
    s.components
        .iter()
        .find(|c| !c.designator.is_empty() && c.designator.eq_ignore_ascii_case(designator))
}

/// Remove the part `designator` and the stubs (a short wire ending in a
/// label or ground symbol that nothing else touches) that were drawn for it.
/// Wires drawn by hand are left, for the user to tidy.
pub(crate) fn remove_part(s: &mut Schematic, designator: &str) -> Result<String, String> {
    let c = find(s, designator).ok_or_else(|| format!("There is no part called {designator}."))?;
    if matches!(c.kind, K::Ground | K::Junction) {
        return Err(format!("{designator} cannot be removed this way."));
    }
    let (id, name) = (c.id, c.designator.clone());
    let pins: Vec<Point> = c.pin_positions().map(|(_, at)| at).collect();

    let mut doomed_wires = Vec::new();
    let mut doomed_labels = Vec::new();
    let mut doomed_grounds = Vec::new();
    for at in pins {
        for w in s.wires.iter().filter(|w| w.a == at || w.b == at) {
            let far = if w.a == at { w.b } else { w.a };
            // Anything else at the far end makes this more than a stub.
            let others = s
                .wires
                .iter()
                .filter(|o| o.id != w.id && (o.a == far || o.b == far))
                .count()
                + s.components
                    .iter()
                    .filter(|o| o.id != id && !matches!(o.kind, K::Ground))
                    .flat_map(|o| o.pin_positions().map(|(_, p)| p).collect::<Vec<_>>())
                    .filter(|p| *p == far)
                    .count();
            let labels: Vec<_> = s.labels.iter().filter(|l| l.position == far).collect();
            let grounds: Vec<_> = s
                .components
                .iter()
                .filter(|g| matches!(g.kind, K::Ground) && g.position == far)
                .collect();
            if others == 0 && (!labels.is_empty() || !grounds.is_empty()) {
                doomed_wires.push(w.id);
                doomed_labels.extend(labels.iter().map(|l| l.id));
                doomed_grounds.extend(grounds.iter().map(|g| g.id));
            }
        }
    }
    s.remove_component(id);
    for w in &doomed_wires {
        s.remove_wire(*w);
    }
    for l in &doomed_labels {
        s.remove_label(*l);
    }
    for g in &doomed_grounds {
        s.remove_component(*g);
    }
    Ok(name)
}

/// Try removing `names` from a copy of `s`.
pub(crate) fn check_remove(s: &Schematic, names: &[String]) -> Result<(), String> {
    let mut trial = s.clone();
    for n in names {
        remove_part(&mut trial, n)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10 V source, two 1 k resistors; the middle net is called VOUT.
    fn divider() -> Schematic {
        crate::examples::voltage_divider()
    }

    fn node_of(s: &Schematic, designator: &str, pin: usize) -> String {
        let n = build_netlist(s);
        let e = n.element(designator).unwrap();
        n.nodes[e.nodes[pin].0].name.clone()
    }

    #[test]
    fn a_part_added_to_a_bus_signal_is_joined_to_it() {
        let mut s = Schematic::new();
        s.add_bus(Point::new(10, -4), Point::new(10, 12));
        for (name, y) in [("R1", 0), ("R2", 6)] {
            let r = K::Resistor { resistance: 1e3 };
            s.add_component_named(r, name, Point::new(0, y));
            s.add_wire(Point::new(2, y), Point::new(10, y));
            s.add_label("D0", Point::new(10, y));
            let g = Point::new(-2, y);
            s.add_component(K::Ground, g);
        }
        add_parts(&mut s, &parse_add("R3 resistor 10k D0 0").unwrap()).unwrap();
        assert_eq!(node_of(&s, "R3", 0), node_of(&s, "R1", 1), "{:?}", s.labels);
        assert_eq!(node_of(&s, "R3", 0), node_of(&s, "R2", 1));
    }

    #[test]
    fn add_lines_are_read() {
        let p =
            parse_add("R5 resistor 10k VOUT 0\n# note\nQ2 npn 2N3904 c b 0\nD1 diode generic a k")
                .unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].designator, "R5");
        assert_eq!(p[0].nets, ["VOUT", "0"]);
        assert!(p[0].summary.contains("10 kΩ"), "{}", p[0].summary);
        assert!(matches!(&p[1].kind, K::Bjt { model, .. } if model == "2N3904"));
        assert!(matches!(&p[2].kind, K::Diode { model } if model == GENERIC_DIODE));
    }

    #[test]
    fn bad_add_lines_are_explained() {
        for (text, needle) in [
            ("R5 resistor 10k VOUT", "2 pins"),
            ("R5 resistor 10k A=VOUT B=0", "pin order"),
            ("R5 resistor banana A B", "R5"),
            ("R5 resistor -1 A B", "above zero"),
            ("R5 toaster 1 A B", "not a part"),
            ("5R resistor 1k A B", "designator"),
            ("D1 diode NOSUCH a k", "no model"),
            ("D1 diode 2N3904 a k", "right kind"),
            ("S1 switch maybe a b", "open or closed"),
            ("# only a comment", "no parts"),
            ("R5 resistor 1k", "should read"),
        ] {
            let e = parse_add(text).unwrap_err();
            assert!(e.contains(needle), "{text}: {e}");
        }
    }

    #[test]
    fn every_listed_kind_builds_and_the_help_names_its_pins() {
        let mut words: Vec<&str> = KINDS.iter().map(|k| k.0).collect();
        for (word, example, _) in KINDS {
            assert!(build_kind(word, example).is_ok(), "{word} {example}");
        }
        words.sort();
        words.dedup();
        assert_eq!(words.len(), KINDS.len(), "each word once");
        let help = help();
        assert_eq!(help.lines().count(), KINDS.len());
        let opamp = format!("- opamp: value is {OPAMPS}; pins in order: in+ in- V+ V- out");
        assert!(help.contains(&opamp), "{help}");
        for part in OPAMP_PARTS {
            assert!(OPAMPS.contains(part), "{part}");
            assert!(build_kind("opamp", part).is_ok(), "{part}");
        }
        assert!(
            help.contains("- lm386:") && help.contains("G1 IN- IN+ GND OUT VS BYP G8"),
            "{help}"
        );
        assert!(
            help.contains("- microphone:") && build_kind("mic", "default").is_ok(),
            "{help}"
        );
        assert!(build_kind("microphone", "1m@1k").is_err());
        assert!(
            help.contains("- lm7805: value is the word default; pins in order: IN GND OUT"),
            "{help}"
        );
        assert!(
            help.contains("- lm317: value is the word default; pins in order: ADJ OUT IN"),
            "{help}"
        );
        assert!(help.contains("- npn:") && help.contains("C B E"), "{help}");
        assert!(
            help.contains("- dff:") && help.contains("D CLK Q QN"),
            "{help}"
        );
    }

    #[test]
    fn logic_and_ic_lines_are_read() {
        let p = parse_add(
            "U1 opamp 741 INP INN VCC VEE OUT\nU2 timer555 default 0 TR OUT RS CT TH DIS VCC\n\
             G1 nand 10n A B Y\nFF1 dff default D CLK Q QN\nCK1 clock 1k CLK\nSW9 logicswitch high D",
        )
        .unwrap();
        assert_eq!(p.len(), 6);
        assert!(matches!(&p[0].kind, K::OpAmp { part } if part == "uA741"));
        assert!(
            matches!(p[2].kind, K::Gate { op: GateOp::Nand, delay } if (delay - 10e-9).abs() < 1e-15)
        );
        assert_eq!(p[3].nets.len(), 4);
        assert!(parse_add("U1 opamp 9999 A B C D E").is_err());
        assert!(parse_add("G1 nand -1 A B Y").is_err());
        assert!(parse_add("S1 logicswitch maybe A").is_err());
    }

    #[test]
    fn an_op_amp_is_added_on_labels_and_joins_its_nets() {
        let mut s = divider();
        let parts = parse_add("U1 opamp uA741 VOUT FB VCC VEE OUTX").unwrap();
        add_parts(&mut s, &parts).unwrap();
        assert_eq!(node_of(&s, "U1", 0), "VOUT");
        assert_eq!(node_of(&s, "U1", 4), "OUTX");
        assert_eq!(node_of(&s, "R1", 1), "VOUT");
    }

    /// Draw the schematic as text: wires `-` `|`, pins and parts by the first
    /// letter of their designator, ground `G`, labels in lower case.
    fn ascii(s: &Schematic) -> String {
        let mut cells: std::collections::BTreeMap<(i32, i32), char> = Default::default();
        for w in &s.wires {
            let (dx, dy) = ((w.b.x - w.a.x).signum(), (w.b.y - w.a.y).signum());
            let mut p = w.a;
            loop {
                let ch = if dy == 0 { '-' } else { '|' };
                let e = cells.entry((p.x, p.y)).or_insert(ch);
                if *e != ch && *e != '+' {
                    *e = '+';
                }
                if p == w.b {
                    break;
                }
                p = Point::new(p.x + dx, p.y + dy);
            }
        }
        for c in &s.components {
            let ch = if matches!(c.kind, K::Ground) {
                'G'
            } else {
                c.designator.chars().next().unwrap_or('?')
            };
            for (_, at) in c.pin_positions() {
                cells.insert((at.x, at.y), 'o');
            }
            cells.insert((c.position.x, c.position.y), ch);
        }
        for l in &s.labels {
            for (i, ch) in l.name.chars().enumerate() {
                cells.insert(
                    (l.position.x + 1 + i as i32, l.position.y),
                    ch.to_ascii_lowercase(),
                );
            }
        }
        let (x1, y1) = (
            cells.keys().map(|k| k.0).max().unwrap_or(0),
            cells.keys().map(|k| k.1).max().unwrap_or(0),
        );
        let (x0, y0) = (
            cells.keys().map(|k| k.0).min().unwrap_or(0),
            cells.keys().map(|k| k.1).min().unwrap_or(0),
        );
        let mut out = String::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                out.push(*cells.get(&(x, y)).unwrap_or(&' '));
            }
            out.push('\n');
        }
        out
    }

    #[test]
    fn a_new_amplifier_is_drawn_with_wires_and_the_right_nets() {
        let mut s = Schematic::new();
        let parts = parse_add(
            "V1 vsource 9 VCC 0
R1 resistor 220k VCC BASE
R2 resistor 22k BASE 0
             Rc resistor 2.2k VCC COL
Re resistor 470 EMIT 0
C1 capacitor 10u INPUT BASE
             C2 capacitor 100u EMIT 0
Q1 npn 2N3904 COL BASE EMIT",
        )
        .unwrap();
        let notes = add_parts(&mut s, &parts).unwrap();
        println!(
            "{}
{notes:?}",
            ascii(&s)
        );
        assert!(notes.iter().any(|n| n.contains("with wires")), "{notes:?}");
        for (d, pin, net) in [
            ("V1", 0, "VCC"),
            ("R1", 1, "BASE"),
            ("R2", 0, "BASE"),
            ("Rc", 1, "COL"),
            ("Re", 0, "EMIT"),
            ("C1", 0, "INPUT"),
            ("C2", 0, "EMIT"),
            ("Q1", 0, "COL"),
            ("Q1", 1, "BASE"),
            ("Q1", 2, "EMIT"),
        ] {
            assert_eq!(node_of(&s, d, pin), net, "{d} pin {pin}");
        }
        assert_eq!(node_of(&s, "Re", 1), "0");
    }

    #[test]
    fn other_new_circuits_are_drawn_and_stay_correct() {
        for (name, text, checks) in [
            (
                "pnp",
                "V1 vsource 9 VCC 0
Re resistor 1k VCC E
Q1 pnp 2N3906 C B E
                 Rb resistor 100k B 0
Rc resistor 2.2k C 0",
                vec![("Q1", 2, "E"), ("Q1", 0, "C"), ("Rb", 0, "B")],
            ),
            (
                "opamp",
                "V1 vsource 12 VCC 0
V2 vsource 5 IN 0
U1 opamp uA741 0 INV VCC 0 OUT
                 R1 resistor 10k IN INV
R2 resistor 100k INV OUT",
                vec![("U1", 1, "INV"), ("R2", 1, "OUT")],
            ),
            (
                "555",
                "V1 vsource 9 VCC 0
U1 timer555 default 0 TRIG OUT VCC CTL THR DIS VCC
                 R1 resistor 1k VCC DIS
R2 resistor 10k DIS THR
C1 capacitor 10u THR 0
                 D1 diode generic OUT LED",
                vec![("R2", 1, "THR"), ("C1", 0, "THR")],
            ),
            (
                "lm386",
                "V1 vsource 9 VCC 0
V2 vsine 0.1@1k IN 0
U1 lm386 default G1 0 IN 0 OUT VCC BYP G8
                 C1 capacitor 10u G1 G8
C2 capacitor 220u OUT SPK
LS1 speaker 8 SPK 0
                 C3 capacitor 10u BYP 0",
                vec![("U1", 0, "G1"), ("U1", 4, "OUT"), ("C1", 1, "G8")],
            ),
            (
                "microphone",
                "V1 vsource 5 VCC 0
R1 resistor 2.2k VCC MIC
MK1 microphone default MIC 0
                 C1 capacitor 1u MIC OUT
R2 resistor 100k OUT 0",
                vec![("MK1", 0, "MIC"), ("C1", 1, "OUT")],
            ),
            (
                "regulators",
                "V1 vsource 12 VIN 0
U1 7805 default VIN 0 FIVE
C1 capacitor 100n FIVE 0
U2 lm317 default ADJ VAR VIN
                 R1 resistor 240 VAR ADJ
R2 resistor 720 ADJ 0",
                vec![("U1", 2, "FIVE"), ("U2", 0, "ADJ"), ("U2", 1, "VAR")],
            ),
        ] {
            let mut s = Schematic::new();
            let parts = parse_add(text).unwrap();
            let notes = add_parts(&mut s, &parts).unwrap_or_else(|e| panic!("{name}: {e}"));
            println!(
                "== {name}: {notes:?}
{}",
                ascii(&s)
            );
            for (d, pin, net) in checks {
                assert_eq!(node_of(&s, d, pin), net, "{name}: {d} pin {pin}");
            }
        }
    }

    #[test]
    fn a_sine_source_is_added_to_an_existing_input() {
        let mut s = Schematic::new();
        let amp = parse_add(
            "V1 vsource 9 VCC 0
R1 resistor 220k VCC BASE
R2 resistor 22k BASE 0
             Rc resistor 2.2k VCC COL
Re resistor 470 EMIT 0
C1 capacitor 10u INPUT BASE
             Q1 npn 2N3904 COL BASE EMIT",
        )
        .unwrap();
        add_parts(&mut s, &amp).unwrap();
        let src = parse_add("Vin ac 10m@1k INPUT 0").unwrap();
        assert!(matches!(
            src[0].kind,
            K::VoltageSource { waveform: Waveform::Sine { amplitude, frequency, .. } }
                if (amplitude - 0.01).abs() < 1e-12 && (frequency - 1000.0).abs() < 1e-9
        ));
        let notes = add_parts(&mut s, &src).unwrap();
        println!(
            "{}
{notes:?}",
            ascii(&s)
        );
        assert_eq!(node_of(&s, "Vin", 0), "INPUT");
        assert_eq!(node_of(&s, "Vin", 1), "0");
        assert!(parse_add("Vin vsine 5 INPUT 0").is_err());
    }

    #[test]
    fn every_part_in_the_palette_can_be_added() {
        use std::mem::discriminant;
        // The same sort of part, whatever its values.
        let same = |a: &K, b: &K| {
            discriminant(a) == discriminant(b)
                && match (a, b) {
                    (K::Bjt { polarity: a, .. }, K::Bjt { polarity: b, .. }) => a == b,
                    (K::Mosfet { polarity: a, .. }, K::Mosfet { polarity: b, .. }) => a == b,
                    (K::Jfet { polarity: a, .. }, K::Jfet { polarity: b, .. }) => a == b,
                    (K::MultiSwitch { form: a, .. }, K::MultiSwitch { form: b, .. }) => a == b,
                    (K::Relay { form: a, .. }, K::Relay { form: b, .. }) => a == b,
                    (
                        K::Transformer {
                            centre_tapped: a, ..
                        },
                        K::Transformer {
                            centre_tapped: b, ..
                        },
                    ) => a == b,
                    (K::Switch { momentary: a, .. }, K::Switch { momentary: b, .. }) => a == b,
                    (K::Gate { op: a, .. }, K::Gate { op: b, .. }) => a == b,
                    (K::SevenSegment { common: a, .. }, K::SevenSegment { common: b, .. })
                    | (K::FourDigit { common: a, .. }, K::FourDigit { common: b, .. }) => a == b,
                    (K::VoltageSource { waveform: a }, K::VoltageSource { waveform: b }) => {
                        discriminant(a) == discriminant(b)
                    }
                    _ => true,
                }
        };
        let can: Vec<K> = KINDS
            .iter()
            .map(|(word, example, _)| build_kind(word, example).unwrap().0)
            .collect();
        for entry in library::palette() {
            let kind = (entry.make)();
            // Ground is net 0.
            if matches!(kind, K::Ground) {
                continue;
            }
            assert!(
                can.iter().any(|k| same(k, &kind)),
                "the assistant cannot add {}",
                entry.name
            );
        }
    }

    #[test]
    fn transformers_are_added_with_their_ratio_and_nets() {
        let text = "T1 transformer 20:1 VOUT 0 SEC 0\nT2 xfmr default VOUT 0 A 0\n\
                    T3 transformer-ct 1:2 VOUT 0 HIGH 0 LOW";
        let parts = parse_add(text).unwrap();
        assert!(matches!(
            parts[0].kind,
            K::Transformer { ratio, centre_tapped: false, .. } if ratio == 20.0
        ));
        assert_eq!(parts[0].summary, "transformer 20:1");
        assert_eq!(parts[1].kind, K::transformer(false));
        assert_eq!(parts[2].summary, "centre-tapped transformer 1:2");
        let mut s = divider();
        add_parts(&mut s, &parts).unwrap();
        for (d, pin, net) in [
            ("T1", 0, "VOUT"),
            ("T1", 2, "SEC"),
            ("T3", 2, "HIGH"),
            ("T3", 4, "LOW"),
        ] {
            assert_eq!(node_of(&s, d, pin), net, "{d} pin {pin}");
        }
        assert_eq!(node_of(&s, "T3", 3), "0");
        assert!(parse_add("T4 transformer ten a 0 b 0").is_err());
        assert!(parse_add("T4 transformer 10:1 a 0 b").is_err());
    }

    #[test]
    fn relays_are_added_with_their_coil_and_the_pins_used() {
        let parts = parse_add(
            "K1 relay 12 VOUT 0 COM NC NO
             K2 relay-dpdt 5V A1=VOUT A2=0 COM1=P NO1=Q COM2=R NC2=T",
        )
        .unwrap();
        assert_eq!(parts[0].kind, K::relay(RelayForm::Spdt, 12.0));
        assert_eq!(parts[0].summary, "SPDT relay, 12 V coil");
        assert_eq!(parts[1].nets, ["VOUT", "0", "P", "-", "Q", "R", "T", "-"]);
        let mut s = divider();
        add_parts(&mut s, &parts).unwrap();
        for (d, pin, net) in [
            ("K1", 0, "VOUT"),
            ("K1", 3, "NC"),
            ("K1", 4, "NO"),
            ("K2", 0, "VOUT"),
            ("K2", 4, "Q"),
            ("K2", 6, "T"),
        ] {
            assert_eq!(node_of(&s, d, pin), net, "{d} pin {pin}");
        }
        assert_eq!(node_of(&s, "K2", 1), "0");
        for bad in ["K3 relay 9 a 0 b c d", "K3 relay five a 0 b c d"] {
            assert!(parse_add(bad).unwrap_err().contains("5, 12 or 24"), "{bad}");
        }
    }

    #[test]
    fn radio_parts_are_added_and_join_their_nets() {
        let parts = parse_add(
            "ANT1 antenna default AIR
C1 capacitor 30p AIR TANK
L1 inductor 240u TANK 0
             C2 varcap 365p TANK 0
D1 diode 1N34A TANK AUDIO
R1 resistor 47k AUDIO 0
             EP1 earphone default AUDIO 0",
        )
        .unwrap();
        assert_eq!(parts[3].kind, K::variable_capacitor());
        assert_eq!(parts[3].summary, "variable capacitor, up to 365 pF");
        let mut s = Schematic::new();
        add_parts(&mut s, &parts).unwrap();
        for (d, pin, net) in [
            ("ANT1", 0, "AIR"),
            ("C2", 0, "TANK"),
            ("D1", 1, "AUDIO"),
            ("EP1", 0, "AUDIO"),
        ] {
            assert_eq!(node_of(&s, d, pin), net, "{d} pin {pin}");
        }
        assert_eq!(s.models.get("1N34A").unwrap().get_or("EG", 0.0), 0.67);
    }

    #[test]
    fn the_values_of_the_new_kinds_are_checked() {
        let p = parse_add(
            "V2 pulse 0:5@2k a 0\nD2 zener default a 0\nD3 diode zener b 0\n\
             LED1 led Green a 0\nS2 button closed a b\nS3 dpdt thrown a b c d e f",
        )
        .unwrap();
        assert!(matches!(
            p[0].kind,
            K::VoltageSource { waveform: Waveform::Pulse { v2, period, width, .. } }
                if v2 == 5.0 && (period - 500e-6).abs() < 1e-12 && width < period / 2.0
        ));
        assert!(
            p[1..3]
                .iter()
                .all(|d| matches!(&d.kind, K::Diode { model } if model == GENERIC_ZENER))
        );
        assert!(matches!(
            p[3].kind,
            K::Led {
                colour: LedColour::Green
            }
        ));
        for bad in [
            "V2 vpulse 5@1k a 0",
            "V2 vpulse 0:5@0 a 0",
            "LED1 led purple a 0",
            "S3 spdt open a b c",
            "S2 button maybe a b",
        ] {
            assert!(parse_add(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_part_with_many_pins_may_name_only_those_it_uses() {
        let p = parse_add("DS1 7seg-cathode red b=SB c=SC com=0").unwrap();
        assert_eq!(p[0].nets, ["-", "SB", "SC", "-", "-", "-", "-", "-", "0"]);
        assert_eq!(connections(&p[0]), "b SB, c SC, COM 0");
        assert!(p[0].summary.contains("common cathode"), "{}", p[0].summary);
        for (bad, needle) in [
            ("DS1 7seg-cathode red b=SB q=SC", "no pin called q"),
            ("DS1 7seg-cathode red b=SB SC", "every pin"),
            ("DS1 7seg-cathode red b=SB B=SC", "twice"),
            ("DS1 7seg-cathode red b= c=SC", "every pin"),
            // Parts with few pins name them all, in order.
            ("R1 resistor 1k p=A n=B", "pin order"),
        ] {
            let e = parse_add(bad).unwrap_err();
            assert!(e.contains(needle), "{bad}: {e}");
        }
    }

    #[test]
    fn an_led_is_wired_to_a_pin_of_a_chip_that_is_already_there() {
        let mut s = Schematic::new();
        s.add_component(
            K::Mcu {
                firmware: String::new(),
                clock: DEFAULT_MCU_CLOCK,
                chip: Default::default(),
            },
            Point::new(0, 0),
        );
        // D1 sits in a row of pins, with others above and below it.
        let parts = parse_add(
            "R1 resistor 220 U1.D1 LA\nLED1 led red LA 0\nR2 resistor 220 u1.d13 LB\n\
             LED2 led green LB 0",
        )
        .unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        let chip = n.element("U1").unwrap();
        let pin = |name: &str| {
            let at = chip.kind.pins().iter().position(|p| p.name == name);
            chip.nodes[at.unwrap()]
        };
        assert_eq!(n.element("R1").unwrap().nodes[0], pin("D1"));
        assert_eq!(n.element("R2").unwrap().nodes[0], pin("D13"));
        assert_ne!(pin("D1"), pin("D13"));
        assert!(n.diagnostics.is_empty(), "{:?}", n.diagnostics);
    }

    #[test]
    fn a_chip_and_a_four_digit_display_are_added_to_a_circuit() {
        let mut s = divider();
        let before = build_netlist(&s);
        let segments: String = ["a", "b", "c", "d", "e", "f", "g"]
            .iter()
            .enumerate()
            .map(|(k, seg)| format!("R{} resistor 220 P{k} {seg}_net\n", k + 20))
            .collect();
        let chip_pins: String = (0..7).map(|k| format!(" D{k}=P{k}")).collect();
        let display_pins: String = ["a", "b", "c", "d", "e", "f", "g"]
            .iter()
            .map(|seg| format!(" {seg}={seg}_net"))
            .collect();
        let text = format!(
            "U1 atmega328p none{chip_pins} D8=0\n{segments}\
             DS1 4digit-cathode red{display_pins} D1=0 D2=0 D3=0 D4=0"
        );
        let parts = parse_add(&text).unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        let (chip, display) = (n.element("U1").unwrap(), n.element("DS1").unwrap());
        for k in 0..7 {
            let r = n.element(&format!("R{}", k + 20)).unwrap();
            assert_eq!(r.nodes, [chip.nodes[k], display.nodes[k]], "segment {k}");
        }
        // Nothing is drawn over anything else.
        let areas: Vec<(&str, egui::Rect)> = s
            .components
            .iter()
            .filter(|c| !matches!(c.kind, K::Ground))
            .map(|c| (c.designator.as_str(), crate::symbols::bounds(c).shrink(0.1)))
            .collect();
        for (i, (a, area)) in areas.iter().enumerate() {
            for (b, other) in &areas[i + 1..] {
                assert!(!area.intersects(*other), "{a} lies over {b}");
            }
        }
        // The unused pins stayed alone, so nothing is said of them, and the
        // circuit that was there is untouched.
        assert!(n.diagnostics.is_empty(), "{:?}", n.diagnostics);
        for e in &before.elements {
            let now = n.element(&e.designator).unwrap();
            for (a, b) in e.nodes.iter().zip(&now.nodes) {
                assert_eq!(before.nodes[a.0].name, n.nodes[b.0].name);
            }
        }
    }

    /// A circuit holding one microcontroller and nothing else.
    fn lone_chip() -> Schematic {
        let mut s = Schematic::new();
        s.add_component(
            K::Mcu {
                firmware: String::new(),
                clock: DEFAULT_MCU_CLOCK,
                chip: Default::default(),
            },
            Point::new(0, 0),
        );
        s
    }

    /// The net of a chip's pin, by the names of both.
    fn chip_net(s: &Schematic, chip: &str, pin: &str) -> NodeId {
        let n = build_netlist(s);
        let e = n.element(chip).unwrap();
        let at = e.kind.pins().iter().position(|p| p.name == pin);
        e.nodes[at.unwrap()]
    }

    #[test]
    fn a_chip_pin_named_without_its_chip_is_that_pin() {
        let mut s = crate::examples::arduino_blink();
        let parts = parse_add("R1 resistor 330 d9 LEDA\nLED2 led red LEDA 0").unwrap();
        let notes = add_parts(&mut s, &parts).unwrap();
        assert!(notes[0].contains("with wires next to"), "{notes:?}");
        let n = build_netlist(&s);
        assert_eq!(n.element("R1").unwrap().nodes[0], chip_net(&s, "U1", "D9"));
        assert!(!s.labels.iter().any(|l| l.name.eq_ignore_ascii_case("D9")));
        // A net the circuit has keeps its meaning.
        let parts = parse_add("R2 resistor 330 D13 0").unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        assert_eq!(n.element("R2").unwrap().nodes[0], chip_net(&s, "U1", "D13"));
    }

    #[test]
    fn a_pin_is_understood_however_it_is_joined_to_its_part() {
        for pin in ["U1:D9", "u1:d9", "U1_D9", "U1-D9", "U1.D9"] {
            let mut s = crate::examples::arduino_blink();
            let text = format!("R1 resistor 330 {pin} LED2:A\nLED2 led red LED2:A 0");
            let notes = add_parts(&mut s, &parse_add(&text).unwrap()).unwrap();
            assert!(notes[0].contains("with wires next to"), "{pin}: {notes:?}");
            let n = build_netlist(&s);
            let (r, led) = (n.element("R1").unwrap(), n.element("LED2").unwrap());
            assert_eq!(r.nodes[0], chip_net(&s, "U1", "D9"), "{pin}");
            assert_eq!(r.nodes[1], led.nodes[0], "{pin}");
        }
    }

    #[test]
    fn a_bare_pin_of_a_new_chip_joins_it() {
        let mut s = divider();
        let parts =
            parse_add("U1 atmega328p none D2=SIG\nR9 resistor 220 D5 0\nR8 resistor 1k SIG 0")
                .unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        assert_eq!(n.element("R9").unwrap().nodes[0], chip_net(&s, "U1", "D5"));
        assert_eq!(n.element("R8").unwrap().nodes[0], chip_net(&s, "U1", "D2"));
    }

    #[test]
    fn a_net_may_still_be_named_like_a_pin() {
        // Of its own pin, on a part other than the chip.
        let mut s = lone_chip();
        let parts = parse_add("DS1 ledbar red A1=A1 K1=0\nR1 resistor 220 U1.D2 A1").unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        let anode = n.element("DS1").unwrap().nodes[0];
        assert_eq!(n.element("R1").unwrap().nodes[1], anode);
        assert_ne!(anode, chip_net(&s, "U1", "A1"));
        // With no chip at all.
        let mut s = divider();
        let parts = parse_add("R9 resistor 1k D9 0\nR8 resistor 1k VOUT D9").unwrap();
        add_parts(&mut s, &parts).unwrap();
        assert_eq!(node_of(&s, "R9", 0), node_of(&s, "R8", 1));
    }

    #[test]
    fn a_bare_pin_is_refused_when_two_chips_have_it() {
        let mut s = lone_chip();
        let parts = parse_add("U2 atmega328p none D2=SIG\nR1 resistor 220 D9 0").unwrap();
        let e = add_parts(&mut s, &parts).unwrap_err();
        assert!(e.contains("U1 or U2") && e.contains("U1.D9"), "{e}");
    }

    #[test]
    fn an_automatic_name_the_model_was_not_told_is_a_new_net() {
        // N001 is what the netlist calls the unconnected pin D0.
        let mut s = crate::examples::arduino_blink();
        let before = build_netlist(&s);
        assert_eq!(chip_net(&s, "U1", "D0"), NodeId(1));
        assert_eq!(before.nodes[1].name, "N001");
        let parts = parse_add("R1 resistor 330 D9 N001\nLED2 led red n001 0").unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        let (r, led) = (n.element("R1").unwrap(), n.element("LED2").unwrap());
        assert_eq!(r.nodes[0], chip_net(&s, "U1", "D9"));
        assert_eq!(r.nodes[1], led.nodes[0]);
        assert_ne!(r.nodes[1], chip_net(&s, "U1", "D0"));
        // The pin can still be asked for by its own name.
        let parts = parse_add("R2 resistor 330 U1.D0 0").unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        assert_eq!(n.element("R2").unwrap().nodes[0], chip_net(&s, "U1", "D0"));
    }

    /// Fail if any part is drawn over another, or the netlist has anything to
    /// say.
    fn assert_clear(s: &Schematic) {
        assert_apart(s);
        let n = build_netlist(s);
        assert!(
            n.diagnostics.is_empty(),
            "{:?}\n{}",
            n.diagnostics,
            ascii(s)
        );
    }

    /// Fail if any part is drawn over another.
    fn assert_apart(s: &Schematic) {
        let areas: Vec<(&str, egui::Rect)> = s
            .components
            .iter()
            .map(|c| (c.designator.as_str(), crate::symbols::bounds(c).shrink(0.2)))
            .collect();
        for (i, (a, area)) in areas.iter().enumerate() {
            for (b, other) in &areas[i + 1..] {
                assert!(!area.intersects(*other), "{a} lies over {b}\n{}", ascii(s));
            }
        }
    }

    #[test]
    fn a_resistor_and_led_are_drawn_with_wires_from_a_chip_pin() {
        for pin in ["D13", "D2", "A0"] {
            let mut s = lone_chip();
            let text = format!("R1 resistor 220 U1.{pin} LA\nLED1 led red LA 0");
            let notes = add_parts(&mut s, &parse_add(&text).unwrap()).unwrap();
            println!("{pin}: {notes:?}\n{}", ascii(&s));
            assert!(notes.iter().any(|n| n.contains("with wires")), "{notes:?}");
            // No labels at all: it is one drawing.
            assert!(s.labels.is_empty(), "{:?}", s.labels);
            assert_clear(&s);
            // Beside the chip, level with the pin it comes from.
            let chip = s.components[0].clone();
            let (_, at) = chip.pin_positions().find(|(d, _)| d.name == pin).unwrap();
            for name in ["R1", "LED1"] {
                let c = find(&s, name).unwrap();
                assert_eq!(c.position.y, at.y, "{pin} {name}");
                assert!((c.position.x - at.x).abs() <= 16, "{pin} {name}");
            }
            let n = build_netlist(&s);
            let (r, led) = (n.element("R1").unwrap(), n.element("LED1").unwrap());
            let index = chip.kind.pins().iter().position(|p| p.name == pin).unwrap();
            assert_eq!(r.nodes[0], n.element("U1").unwrap().nodes[index]);
            assert_eq!(r.nodes[1], led.nodes[0]);
            assert!(led.nodes[1].is_ground() && !led.nodes[0].is_ground());
        }
    }

    #[test]
    fn leds_on_neighbouring_pins_are_all_wired_without_overlapping() {
        let mut s = lone_chip();
        let text: String = (2..5)
            .map(|k| format!("R{k} resistor 220 U1.D{k} N{k}x\nLED{k} led red N{k}x 0\n"))
            .collect();
        let notes = add_parts(&mut s, &parse_add(&text).unwrap()).unwrap();
        println!("{notes:?}\n{}", ascii(&s));
        assert!(s.labels.is_empty(), "{}", ascii(&s));
        assert_clear(&s);
        // One at a time works too, as when the user asks again.
        add_parts(
            &mut s,
            &parse_add("R9 resistor 220 U1.D5 Q\nLED9 led green Q 0").unwrap(),
        )
        .unwrap();
        assert!(s.labels.is_empty(), "{}", ascii(&s));
        assert_clear(&s);
    }

    /// Fail unless the parts `names` are level with each other in each row,
    /// the rows evenly spaced and the columns lined up.
    fn assert_rows(s: &Schematic, rows: &[[&str; 2]]) {
        let at = |name: &str| find(s, name).unwrap().position;
        let mut ys = Vec::new();
        for [first, second] in rows {
            assert_eq!(at(first).y, at(second).y, "{}", ascii(s));
            assert_eq!(at(first).x, at(rows[0][0]).x, "{}", ascii(s));
            assert_eq!(at(second).x, at(rows[0][1]).x, "{}", ascii(s));
            ys.push(at(first).y);
        }
        ys.sort();
        let gaps: Vec<i32> = ys.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(gaps.iter().all(|&g| g == gaps[0]), "{gaps:?}\n{}", ascii(s));
    }

    #[test]
    fn matching_chains_on_neighbouring_pins_are_drawn_in_even_rows() {
        // Either side of the chip, and with more rows than three.
        for pins in [
            &["D2", "D3", "D4"][..],
            &["D8", "D9"],
            &["A0", "A1", "A2"],
            &["D2", "D3", "D4", "D5", "D6"],
        ] {
            let mut s = lone_chip();
            let text: String = pins
                .iter()
                .enumerate()
                .map(|(i, pin)| format!("R{i} resistor 220 U1.{pin} N{i}x\nL{i} led red N{i}x 0\n"))
                .collect();
            let notes = add_parts(&mut s, &parse_add(&text).unwrap()).unwrap();
            println!("{pins:?}: {notes:?}\n{}", ascii(&s));
            assert!(notes.iter().any(|n| n.contains("even rows")), "{notes:?}");
            assert!(s.labels.is_empty(), "{}", ascii(&s));
            assert_clear(&s);
            let names: Vec<(String, String)> = (0..pins.len())
                .map(|i| (format!("R{i}"), format!("L{i}")))
                .collect();
            let rows: Vec<[&str; 2]> = names.iter().map(|(r, l)| [&r[..], &l[..]]).collect();
            assert_rows(&s, &rows);
            for (i, pin) in pins.iter().enumerate() {
                let r = build_netlist(&s).element(&format!("R{i}")).unwrap().nodes[0];
                assert_eq!(r, chip_net(&s, "U1", pin), "{pin}");
            }
        }
    }

    #[test]
    fn single_parts_and_open_ends_line_up_too() {
        for text in [
            "S1 pushbutton open U1.D2 0\nS2 pushbutton open U1.D3 0\nS3 pushbutton open U1.D4 0",
            "R1 resistor 1k U1.D2 OUTA\nR2 resistor 1k U1.D3 OUTB",
        ] {
            let mut s = lone_chip();
            let notes = add_parts(&mut s, &parse_add(text).unwrap()).unwrap();
            println!("{notes:?}\n{}", ascii(&s));
            assert!(notes.iter().any(|n| n.contains("even rows")), "{notes:?}");
            assert_apart(&s);
            let xs: HashSet<i32> = s
                .components
                .iter()
                .filter(|c| matches!(c.kind, K::Switch { .. } | K::Resistor { .. }))
                .map(|c| c.position.x)
                .collect();
            assert_eq!(xs.len(), 1, "{}", ascii(&s));
        }
    }

    #[test]
    fn unlike_chains_are_drawn_one_at_a_time() {
        let mut s = lone_chip();
        let text = "R1 resistor 220 U1.D2 X\nL1 led red X 0\nC1 capacitor 100n U1.D3 0";
        let notes = add_parts(&mut s, &parse_add(text).unwrap()).unwrap();
        println!("{notes:?}\n{}", ascii(&s));
        assert!(!notes.iter().any(|n| n.contains("even rows")), "{notes:?}");
        assert_clear(&s);
    }

    #[test]
    fn a_chain_leaves_an_ordinary_circuit_by_wire() {
        let mut s = divider();
        let labels = s.labels.len();
        let text = "R9 resistor 1k VOUT X\nD9 led yellow X Y\nR8 resistor 100 Y 0";
        let notes = add_parts(&mut s, &parse_add(text).unwrap()).unwrap();
        println!("{notes:?}\n{}", ascii(&s));
        assert_eq!(s.labels.len(), labels, "{}", ascii(&s));
        assert_clear(&s);
        assert_eq!(node_of(&s, "R9", 0), "VOUT");
        assert_eq!(node_of(&s, "R9", 1), node_of(&s, "D9", 0));
        assert_eq!(node_of(&s, "D9", 1), node_of(&s, "R8", 0));
        assert_eq!(node_of(&s, "R8", 1), "0");
    }

    #[test]
    fn resistors_for_a_new_display_are_wired_to_the_chip() {
        let mut s = lone_chip();
        let text = "R1 resistor 220 U1.D2 SA\nR2 resistor 220 U1.D5 SB\n\
                    DS1 7seg-cathode red a=SA b=SB COM=0";
        let notes = add_parts(&mut s, &parse_add(text).unwrap()).unwrap();
        println!("{notes:?}\n{}", ascii(&s));
        assert!(notes[0].contains("R1 drawn with wires"), "{notes:?}");
        // Only the display's side of each net needs its name.
        let mut names: Vec<&str> = s.labels.iter().map(|l| l.name.as_str()).collect();
        names.sort();
        assert_eq!(names, ["SA", "SA", "SB", "SB"]);
        // (Its other segments are rightly reported as unconnected.)
        assert_apart(&s);
        assert_eq!(node_of(&s, "DS1", 0), "SA");
        assert_eq!(node_of(&s, "R2", 1), "SB");
    }

    #[test]
    fn nothing_may_ground_a_pin_that_was_not_meant_to_be() {
        // No ground symbol yet: a wire from D3 onto one being added with the
        // part must still be refused.
        let s = lone_chip();
        let before = build_netlist(&s);
        let mut bad = s;
        let chip = bad.components[0].clone();
        let (_, at) = chip.pin_positions().find(|(d, _)| d.name == "D3").unwrap();
        let ground = bad.add_component(K::Ground, Point::new(at.x - 4, at.y));
        let ground = bad.component(ground).unwrap().position;
        bad.add_wire(at, ground);
        let e = verify(&bad, &before, &[], &HashMap::new()).unwrap_err();
        assert!(e.contains("joined"), "{e}");
    }

    #[test]
    fn a_pin_of_another_new_part_stands_for_its_net() {
        let mut s = Schematic::new();
        // D13 is named only from the resistor's side, D2 from both sides, and
        // the chip's D3 is given a net that the other resistor refers to.
        let parts = parse_add(
            "U1 atmega328p none D2=U1.D2 D3=SIG\nR1 resistor 220 U1.D13 0\n\
             R2 resistor 220 u1.d2 0\nR3 resistor 220 U1.D3 0",
        )
        .unwrap();
        add_parts(&mut s, &parts).unwrap();
        let n = build_netlist(&s);
        let chip = n.element("U1").unwrap();
        for (resistor, pin) in [("R1", "D13"), ("R2", "D2"), ("R3", "D3")] {
            let at = chip.kind.pins().iter().position(|p| p.name == pin);
            let node = chip.nodes[at.unwrap()];
            assert_eq!(n.element(resistor).unwrap().nodes[0], node, "{resistor}");
        }
        assert!(n.diagnostics.is_empty(), "{:?}", n.diagnostics);
    }

    #[test]
    fn a_chip_can_only_run_a_program_the_circuit_has() {
        let parts = parse_add("U1 atmega328p main.ino D13=a").unwrap();
        let mut s = Schematic::new();
        let e = add_parts(&mut s.clone(), &parts).unwrap_err();
        assert!(e.contains("no program file called main.ino"), "{e}");
        s.sources.insert(
            "main.ino".into(),
            dunbrec_core::SourceFile {
                language: dunbrec_core::SourceLanguage::Cpp,
                text: "void setup() {}\n".into(),
            },
        );
        add_parts(&mut s, &parts).unwrap();
        assert!(
            s.components
                .iter()
                .any(|c| matches!(&c.kind, K::Mcu { firmware, .. } if firmware == "main.ino"))
        );
    }

    #[test]
    fn remove_lines_are_read() {
        assert_eq!(parse_remove("R1\n\n# x\nC2").unwrap(), ["R1", "C2"]);
        assert!(parse_remove("R1 R2").is_err());
        assert!(parse_remove("").is_err());
    }

    #[test]
    fn a_new_part_joins_a_named_net_and_ground() {
        let mut s = divider();
        let parts = parse_add("R9 resistor 4k7 VOUT 0").unwrap();
        let notes = add_parts(&mut s, &parts).unwrap();
        assert!(
            notes[0].contains("R9") && notes[0].contains("wires"),
            "{notes:?}"
        );
        assert_eq!(node_of(&s, "R9", 0), "VOUT");
        assert_eq!(node_of(&s, "R9", 1), "0");
        // The original circuit is unchanged electrically.
        assert_eq!(node_of(&s, "R1", 1), "VOUT");
        assert_eq!(node_of(&s, "R2", 0), "VOUT");
        assert!(build_netlist(&s).diagnostics.is_empty());
    }

    #[test]
    fn new_parts_go_below_the_drawing_without_overlap() {
        let mut s = divider();
        let lowest = s.components.iter().map(|c| c.position.y).max().unwrap();
        let existing = s.components.len();
        add_parts(
            &mut s,
            &parse_add("R9 resistor 1k A B\nR8 resistor 1k B C").unwrap(),
        )
        .unwrap();
        for c in &s.components[existing..] {
            if !matches!(c.kind, K::Ground) {
                assert!(c.position.y > lowest, "{:?}", c.position);
            }
        }
    }

    #[test]
    fn an_unnamed_net_is_named_so_new_parts_can_join_it() {
        let mut s = divider();
        s.labels.clear();
        let n = build_netlist(&s);
        let mid = n.element("R1").unwrap().nodes[1];
        let mid_name = n.nodes[mid.0].name.clone();
        assert!(mid_name.starts_with('N'), "{mid_name}");
        // A display has too many pins to wire, so it goes below the drawing
        // on labels.
        let line = format!("DS9 7seg-cathode red a={mid_name} COM=0");
        let parts = parse_add(&line).unwrap();
        let notes = add_parts(&mut s, &parts).unwrap();
        assert!(notes.iter().any(|n| n.contains("Named a net")), "{notes:?}");
        let after = build_netlist(&s);
        assert_eq!(
            after.element("DS9").unwrap().nodes[0],
            after.element("R1").unwrap().nodes[1]
        );
        assert_eq!(
            after.element("R2").unwrap().nodes[0],
            after.element("R1").unwrap().nodes[1]
        );
    }

    /// True if the note on `designator` says it was wired in place.
    fn wired_in(notes: &[String], designator: &str) -> bool {
        let start = format!("{designator} is drawn with wires");
        notes.iter().any(|n| n.starts_with(&start))
    }

    #[test]
    fn parts_that_join_only_at_ground_are_warned_of() {
        let warning = |add: &str| {
            let mut s = divider();
            let notes = add_parts(&mut s, &parse_add(add).unwrap()).unwrap();
            notes.into_iter().find(|n| n.starts_with(WARNING))
        };
        // A made-up supply: the pair hangs from ground alone.
        let w = warning("R5 resistor 330 VCC A\nLED5 led red A 0").unwrap();
        assert!(
            w.contains("R5, LED5") && w.contains("only at ground"),
            "{w}"
        );
        let w = warning("R5 resistor 330 P Q").unwrap();
        assert!(w.contains("nowhere"), "{w}");
        // Only the loose one of two is named.
        let w = warning("R5 resistor 1k VOUT 0\nR6 resistor 1k FAR 0").unwrap();
        assert!(w.contains("R6") && !w.contains("R5"), "{w}");
        for fine in [
            "R5 resistor 1k VOUT 0",
            "R5 resistor 1k VOUT X\nR6 resistor 1k X 0",
            "V5 vsource 5 P 0\nR5 resistor 1k P 0",
        ] {
            assert_eq!(warning(fine), None, "{fine}");
        }
        // Building into an empty circuit joins nothing, and need not.
        let mut empty = Schematic::new();
        let parts = parse_add("R5 resistor 1k P 0").unwrap();
        let notes = add_parts(&mut empty, &parts).unwrap();
        assert!(!notes.iter().any(|n| n.starts_with(WARNING)), "{notes:?}");
    }

    #[test]
    fn a_part_with_several_pins_is_wired_beside_the_circuit() {
        let mut s = divider();
        let lowest = points_of(&s).map(|p| p.y).max().unwrap();
        let notes = add_parts(&mut s, &parse_add("Q9 npn 2N3904 VOUT B 0").unwrap()).unwrap();
        assert!(wired_in(&notes, "Q9"), "{notes:?}");
        let q = s.components.iter().find(|c| c.designator == "Q9").unwrap();
        assert!(q.position.y <= lowest + 10, "{:?}", q.position);
        // The collector is on VOUT by wire; only the new net has a name.
        assert_eq!(s.labels.iter().filter(|l| l.name == "VOUT").count(), 1);
        assert_eq!(s.labels.iter().filter(|l| l.name == "B").count(), 1);
        let n = build_netlist(&s);
        let q = n.element("Q9").unwrap();
        assert_eq!(q.nodes[0], n.element("R1").unwrap().nodes[1]);
        assert!(q.nodes[2].is_ground());
    }

    #[test]
    fn two_pins_of_one_new_net_are_wired_to_each_other() {
        let mut s = divider();
        let parts = parse_add("U5 opamp LM358 VOUT FB SUPPLY 0 FB").unwrap();
        let notes = add_parts(&mut s, &parts).unwrap();
        assert!(wired_in(&notes, "U5"), "{notes:?}");
        assert_eq!(s.labels.iter().filter(|l| l.name == "FB").count(), 1);
        let n = build_netlist(&s);
        let u = n.element("U5").unwrap();
        assert_eq!(u.nodes[1], u.nodes[4]);
    }

    #[test]
    fn parts_join_one_another_through_a_new_transistor() {
        let mut s = crate::examples::examples()
            .iter()
            .find(|e| e.name == "Arduino blink")
            .map(|e| (e.build)())
            .unwrap();
        let parts = parse_add(
            "R6 resistor 1k U1.D9 BASE\nQ1 npn 2N3904 LOAD BASE 0\nR7 resistor 330 U1.D8 LOAD",
        )
        .unwrap();
        let notes = add_parts(&mut s, &parts).unwrap();
        assert!(wired_in(&notes, "Q1"), "{notes:?}");
        assert!(!notes.iter().any(|n| n.contains("below")), "{notes:?}");
        let n = build_netlist(&s);
        let q = n.element("Q1").unwrap();
        assert_eq!(q.nodes[1], n.element("R6").unwrap().nodes[1]);
        assert_eq!(q.nodes[0], n.element("R7").unwrap().nodes[1]);
    }

    #[test]
    fn a_part_between_existing_nets_is_drawn_with_wires() {
        let mut s = divider();
        let (grounds, labels, wires) = (
            s.components
                .iter()
                .filter(|c| matches!(c.kind, K::Ground))
                .count(),
            s.labels.len(),
            s.wires.len(),
        );
        let before = build_netlist(&s);
        let notes = add_parts(&mut s, &parse_add("C9 capacitor 100n VOUT 0").unwrap()).unwrap();
        assert!(notes[0].contains("wires"), "{notes:?}");
        // No second ground symbol and no labels: it is wired to the existing ones.
        assert_eq!(
            s.components
                .iter()
                .filter(|c| matches!(c.kind, K::Ground))
                .count(),
            grounds
        );
        assert_eq!(s.labels.len(), labels);
        assert!(s.wires.len() > wires);
        assert_eq!(node_of(&s, "C9", 0), "VOUT");
        assert_eq!(node_of(&s, "C9", 1), "0");
        // The circuit it was added to is electrically what it was.
        let after = build_netlist(&s);
        for e in &before.elements {
            let new = after.element(&e.designator).unwrap();
            for (a, b) in e.nodes.iter().zip(&new.nodes) {
                assert_eq!(before.nodes[a.0].name, after.nodes[b.0].name);
            }
        }
        assert!(after.diagnostics.is_empty(), "{:?}", after.diagnostics);
    }

    #[test]
    fn a_part_on_an_unnamed_net_is_wired_straight_to_a_pin() {
        let mut s = divider();
        s.labels.clear();
        let n = build_netlist(&s);
        let mid = n.nodes[n.element("R1").unwrap().nodes[1].0].name.clone();
        let notes = add_parts(
            &mut s,
            &parse_add(&format!("R9 resistor 1k {mid} 0")).unwrap(),
        )
        .unwrap();
        assert!(notes[0].contains("wires"), "{notes:?}");
        assert!(s.labels.is_empty(), "no label was needed");
        let after = build_netlist(&s);
        assert_eq!(
            after.element("R9").unwrap().nodes[0],
            after.element("R1").unwrap().nodes[1]
        );
    }

    #[test]
    fn several_wired_parts_do_not_disturb_each_other() {
        let mut s = divider();
        let parts =
            parse_add("C1 capacitor 100n VOUT 0\nR8 resistor 10k VOUT 0\nR7 resistor 1k VOUT 0")
                .unwrap();
        add_parts(&mut s, &parts).unwrap();
        for d in ["C1", "R8", "R7"] {
            assert_eq!(node_of(&s, d, 0), "VOUT", "{d}");
            assert_eq!(node_of(&s, d, 1), "0", "{d}");
        }
        assert_eq!(node_of(&s, "R1", 1), "VOUT");
    }

    #[test]
    fn a_brand_new_net_joins_only_the_new_parts() {
        let mut s = divider();
        let parts = parse_add("R7 resistor 1k MID 0\nC7 capacitor 1u MID 0").unwrap();
        add_parts(&mut s, &parts).unwrap();
        assert_eq!(node_of(&s, "R7", 0), "MID");
        assert_eq!(node_of(&s, "C7", 0), "MID");
    }

    #[test]
    fn a_taken_designator_is_refused() {
        let mut s = divider();
        let e = add_parts(&mut s, &parse_add("R1 resistor 1k A B").unwrap()).unwrap_err();
        assert!(e.contains("already"), "{e}");
        let dup = parse_add("R9 resistor 1k A B\nr9 resistor 1k A B").unwrap();
        assert!(check_add(&divider(), &dup).is_err());
    }

    #[test]
    fn semiconductors_bring_their_models() {
        let mut s = divider();
        let parts = parse_add("Q5 npn 2N3904 VOUT B 0\nD5 diode generic B 0").unwrap();
        add_parts(&mut s, &parts).unwrap();
        assert!(s.models.get("2N3904").is_some());
        assert!(s.models.get(GENERIC_DIODE).is_some());
        assert!(
            build_netlist(&s)
                .diagnostics
                .iter()
                .all(|d| !matches!(d, dunbrec_core::Diagnostic::MissingModel { .. }))
        );
    }

    #[test]
    fn removing_a_part_takes_its_stubs_with_it() {
        let mut s = divider();
        let (c, w, l) = (s.components.len(), s.wires.len(), s.labels.len());
        // New nets, so it goes below the drawing on stubs and labels.
        add_parts(&mut s, &parse_add("R9 resistor 4k7 MID 0").unwrap()).unwrap();
        assert!(s.components.len() > c);
        remove_part(&mut s, "r9").unwrap();
        assert_eq!(
            (s.components.len(), s.wires.len(), s.labels.len()),
            (c, w, l)
        );
    }

    #[test]
    fn removing_a_hand_wired_part_keeps_the_wires_and_unknowns_fail() {
        let mut s = divider();
        let wires = s.wires.len();
        remove_part(&mut s, "R1").unwrap();
        assert!(s.components.iter().all(|c| c.designator != "R1"));
        assert_eq!(s.wires.len(), wires, "hand-drawn wires stay");
        assert!(remove_part(&mut s, "R99").is_err());
        assert!(check_remove(&divider(), &["R1".into(), "R99".into()]).is_err());
    }

    #[test]
    fn describe_names_the_part() {
        let s = divider();
        assert!(describe(&s, "r1").unwrap().contains("1 kΩ"));
        assert_eq!(describe(&s, "R99"), None);
    }
}
