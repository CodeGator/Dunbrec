//! The graphical schematic: components placed on a grid, wires and net labels.
//!
//! Coordinates are integer grid units. The simulator never sees this layer
//! directly; it works on the [`Netlist`](crate::netlist::Netlist) produced by
//! [`build_netlist`](crate::netlist::build_netlist).

use std::collections::{BTreeMap, HashSet};
use std::ops::{Add, Sub};
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::models::{DeviceModel, ModelKind, ModelLibrary};

/// How far from the middle of a drawing an item may be, in grid units: far
/// beyond any drawing, and safe to add and multiply.
pub const COORDINATE_LIMIT: u32 = 1 << 24;
/// Item numbers in a file stay below this, leaving as many again for new ones.
const ID_LIMIT: u32 = u32::MAX / 2;

/// A point on the schematic grid.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize,
)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

impl Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        Point::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        Point::new(self.x - o.x, self.y - o.y)
    }
}

/// Rotation of a placed component, in 90° steps (counter-clockwise in maths
/// coordinates; the UI decides how y maps to the screen).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Rotation {
    #[default]
    R0,
    R90,
    R180,
    R270,
}

impl Rotation {
    pub fn apply(self, p: Point) -> Point {
        match self {
            Rotation::R0 => p,
            Rotation::R90 => Point::new(-p.y, p.x),
            Rotation::R180 => Point::new(-p.x, -p.y),
            Rotation::R270 => Point::new(p.y, -p.x),
        }
    }

    pub fn rotated_cw(self) -> Self {
        match self {
            Rotation::R0 => Rotation::R270,
            Rotation::R90 => Rotation::R0,
            Rotation::R180 => Rotation::R90,
            Rotation::R270 => Rotation::R180,
        }
    }

    pub fn rotated_ccw(self) -> Self {
        match self {
            Rotation::R0 => Rotation::R90,
            Rotation::R90 => Rotation::R180,
            Rotation::R180 => Rotation::R270,
            Rotation::R270 => Rotation::R0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ComponentId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WireId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LabelId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BusId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GroupId(pub u32);

/// Which simulation domain a pin belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PinDomain {
    Analog,
    /// A logic input: reads its net's voltage against the input thresholds.
    DigitalIn,
    /// A logic output: drives its net to the logic level.
    DigitalOut,
    /// A microcontroller I/O pin: output, input or input with pull-up,
    /// as the firmware decides.
    DigitalIo,
}

/// Static description of one pin of a component kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinDef {
    pub name: &'static str,
    /// Offset from the component origin before rotation/mirroring.
    pub offset: Point,
    pub domain: PinDomain,
}

const fn pin(name: &'static str, x: i32, y: i32) -> PinDef {
    PinDef {
        name,
        offset: Point::new(x, y),
        domain: PinDomain::Analog,
    }
}

const TWO_TERMINAL: &[PinDef] = &[pin("p", -2, 0), pin("n", 2, 0)];
const VOLTAGE_SOURCE: &[PinDef] = &[pin("+", 0, -2), pin("-", 0, 2)];
/// Current flows into the source at `in` and out of it at `out` (arrow points
/// from `in` to `out`). Matches SPICE `I<name> in out <value>`.
const CURRENT_SOURCE: &[PinDef] = &[pin("in", 0, 2), pin("out", 0, -2)];
const DIODE: &[PinDef] = &[pin("A", -2, 0), pin("K", 2, 0)];
const SCR: &[PinDef] = &[pin("A", -2, 0), pin("K", 2, 0), pin("G", 1, 2)];
const TRIAC: &[PinDef] = &[pin("MT1", -2, 0), pin("MT2", 2, 0), pin("G", 1, 2)];
const BRIDGE: &[PinDef] = &[
    pin("AC1", -3, 0),
    pin("AC2", 3, 0),
    pin("+", 0, -3),
    pin("-", 0, 3),
];
/// TL431 pins in package order: the reference, anode and cathode.
const TL431: &[PinDef] = &[pin("REF", -2, 0), pin("A", 0, 2), pin("K", 0, -2)];
const BJT: &[PinDef] = &[pin("C", 2, -2), pin("B", -2, 0), pin("E", 2, 2)];
const MOSFET: &[PinDef] = &[pin("D", 2, -2), pin("G", -2, 0), pin("S", 2, 2)];
const JUNCTION: &[PinDef] = &[pin("j", 0, 0)];
const GROUND: &[PinDef] = &[pin("gnd", 0, 0)];
const SPDT: &[PinDef] = &[pin("C", -2, 0), pin("1", 2, -1), pin("2", 2, 1)];
const DPST: &[PinDef] = &[
    pin("1a", -2, -1),
    pin("1b", 2, -1),
    pin("2a", -2, 1),
    pin("2b", 2, 1),
];
const DPDT: &[PinDef] = &[
    pin("C1", -2, -2),
    pin("1A", 2, -3),
    pin("1B", 2, -1),
    pin("C2", -2, 2),
    pin("2A", 2, 1),
    pin("2B", 2, 3),
];
const POT: &[PinDef] = &[pin("A", -2, 0), pin("B", 2, 0), pin("W", 0, -2)];
/// Relay pins: the coil's two on the left, then each contact's common pin at
/// the bottom and its two throws at the top.
const RELAY_SPDT: &[PinDef] = &[
    pin("A1", -3, -3),
    pin("A2", -3, 3),
    pin("COM", 2, 3),
    pin("NC", 0, -3),
    pin("NO", 4, -3),
];
const RELAY_DPDT: &[PinDef] = &[
    pin("A1", -3, -3),
    pin("A2", -3, 3),
    pin("COM1", 2, 3),
    pin("NC1", 0, -3),
    pin("NO1", 4, -3),
    pin("COM2", 10, 3),
    pin("NC2", 8, -3),
    pin("NO2", 12, -3),
];
/// Transformer pins: the primary on the left, the secondary on the right. The
/// top pin of each winding is in phase with the other's.
const OPTO: &[PinDef] = &[
    pin("A", -3, -2),
    pin("K", -3, 2),
    pin("C", 3, -2),
    pin("E", 3, 2),
];
const TRANSFORMER: &[PinDef] = &[
    pin("P1", -3, -2),
    pin("P2", -3, 2),
    pin("S1", 3, -2),
    pin("S2", 3, 2),
];
/// The same with the secondary's centre tap, CT, between its ends.
const TRANSFORMER_CT: &[PinDef] = &[
    pin("P1", -3, -2),
    pin("P2", -3, 2),
    pin("S1", 3, -2),
    pin("CT", 3, 0),
    pin("S2", 3, 2),
];
const fn din(name: &'static str, x: i32, y: i32) -> PinDef {
    PinDef {
        name,
        offset: Point::new(x, y),
        domain: PinDomain::DigitalIn,
    }
}

const fn dout(name: &'static str, x: i32, y: i32) -> PinDef {
    PinDef {
        name,
        offset: Point::new(x, y),
        domain: PinDomain::DigitalOut,
    }
}

const GATE2: &[PinDef] = &[din("A", -3, -1), din("B", -3, 1), dout("Y", 3, 0)];
const INVERTER: &[PinDef] = &[din("A", -3, 0), dout("Y", 3, 0)];
const DFF: &[PinDef] = &[
    din("D", -3, -1),
    din("CLK", -3, 1),
    dout("Q", 3, -1),
    dout("QN", 3, 1),
];
const COUNTER4: &[PinDef] = &[
    din("CLK", -3, 0),
    dout("Q0", 3, -3),
    dout("Q1", 3, -1),
    dout("Q2", 3, 1),
    dout("Q3", 3, 3),
];
const LOGIC_SOURCE: &[PinDef] = &[dout("Y", 3, 0)];

/// 74HC165 pins: the controls, serial input and eight parallel inputs on the
/// left, the last stage and its complement on the right.
const HC165: &[PinDef] = &[
    din("/PL", -5, -11),
    din("CP", -5, -9),
    din("/CE", -5, -7),
    din("DS", -5, -5),
    din("D0", -5, -3),
    din("D1", -5, -1),
    din("D2", -5, 1),
    din("D3", -5, 3),
    din("D4", -5, 5),
    din("D5", -5, 7),
    din("D6", -5, 9),
    din("D7", -5, 11),
    dout("Q7", 5, -1),
    dout("/Q7", 5, 1),
];

/// 74HC138 pins: the address and three enables on the left, the eight active-low
/// outputs on the right.
const HC138: &[PinDef] = &[
    din("A0", -5, -5),
    din("A1", -5, -3),
    din("A2", -5, -1),
    din("/E1", -5, 1),
    din("/E2", -5, 3),
    din("E3", -5, 5),
    dout("/Y0", 5, -7),
    dout("/Y1", 5, -5),
    dout("/Y2", 5, -3),
    dout("/Y3", 5, -1),
    dout("/Y4", 5, 1),
    dout("/Y5", 5, 3),
    dout("/Y6", 5, 5),
    dout("/Y7", 5, 7),
];

/// CD4511 pins: the BCD code (A the lowest bit) and the three controls on the
/// left, the seven segments on the right.
const CD4511: &[PinDef] = &[
    din("A", -5, -7),
    din("B", -5, -5),
    din("C", -5, -3),
    din("D", -5, -1),
    din("/LT", -5, 1),
    din("/BI", -5, 3),
    din("LE", -5, 5),
    dout("a", 5, -7),
    dout("b", 5, -5),
    dout("c", 5, -3),
    dout("d", 5, -1),
    dout("e", 5, 1),
    dout("f", 5, 3),
    dout("g", 5, 5),
];

/// 74HC151 pins: select, enable and eight data inputs on the left, the output
/// and its complement on the right.
const HC151: &[PinDef] = &[
    din("S0", -5, -11),
    din("S1", -5, -9),
    din("S2", -5, -7),
    din("/E", -5, -5),
    din("D0", -5, -3),
    din("D1", -5, -1),
    din("D2", -5, 1),
    din("D3", -5, 3),
    din("D4", -5, 5),
    din("D5", -5, 7),
    din("D6", -5, 9),
    din("D7", -5, 11),
    dout("Y", 5, -1),
    dout("/Y", 5, 1),
];

/// 74HC157 pins: select, enable and the two inputs of each of four switches on
/// the left, the four outputs on the right.
const HC157: &[PinDef] = &[
    din("S", -5, -9),
    din("/E", -5, -7),
    din("1A", -5, -5),
    din("1B", -5, -3),
    din("2A", -5, -1),
    din("2B", -5, 1),
    din("3A", -5, 3),
    din("3B", -5, 5),
    din("4A", -5, 7),
    din("4B", -5, 9),
    dout("1Y", 5, -3),
    dout("2Y", 5, -1),
    dout("3Y", 5, 1),
    dout("4Y", 5, 3),
];

/// 74HC14 pins: six Schmitt-trigger inverters, input on the left and output
/// on the right, side by side.
const HC14: &[PinDef] = &[
    din("1A", -5, -5),
    din("2A", -5, -3),
    din("3A", -5, -1),
    din("4A", -5, 1),
    din("5A", -5, 3),
    din("6A", -5, 5),
    dout("1Y", 5, -5),
    dout("2Y", 5, -3),
    dout("3Y", 5, -1),
    dout("4Y", 5, 1),
    dout("5Y", 5, 3),
    dout("6Y", 5, 5),
];

/// 74HC595 pins by what they do. The latch clock comes before the shift
/// clock, so that when one wire drives both, the latch takes what was there
/// before the shift, as in the real chip.
const HC595: &[PinDef] = &[
    din("SER", -5, -7),
    din("RCLK", -5, -1),
    din("SRCLK", -5, -3),
    din("/SRCLR", -5, 3),
    din("/OE", -5, 5),
    dout("QA", 5, -9),
    dout("QB", 5, -7),
    dout("QC", 5, -5),
    dout("QD", 5, -3),
    dout("QE", 5, -1),
    dout("QF", 5, 1),
    dout("QG", 5, 3),
    dout("QH", 5, 5),
    dout("QH'", 5, 9),
];

/// MAX7219 pins by what they do: LOAD before CLK, for the same reason as the
/// 74HC595's clocks.
const MAX7219: &[PinDef] = &[
    din("DIN", -6, -17),
    din("LOAD", -6, -13),
    din("CLK", -6, -15),
    dout("DOUT", -6, 15),
    dout("DIG0", 6, 1),
    dout("DIG1", 6, 3),
    dout("DIG2", 6, 5),
    dout("DIG3", 6, 7),
    dout("DIG4", 6, 9),
    dout("DIG5", 6, 11),
    dout("DIG6", 6, 13),
    dout("DIG7", 6, 15),
    dout("A", 6, -17),
    dout("B", 6, -15),
    dout("C", 6, -13),
    dout("D", 6, -11),
    dout("E", 6, -9),
    dout("F", 6, -7),
    dout("G", 6, -5),
    dout("DP", 6, -3),
];

/// ULN2003 pins in package order.
const ULN2003: &[PinDef] = &[
    pin("IN1", -5, -7),
    pin("IN2", -5, -5),
    pin("IN3", -5, -3),
    pin("IN4", -5, -1),
    pin("IN5", -5, 1),
    pin("IN6", -5, 3),
    pin("IN7", -5, 5),
    pin("GND", -5, 7),
    pin("COM", 5, 7),
    pin("OUT7", 5, 5),
    pin("OUT6", 5, 3),
    pin("OUT5", 5, 1),
    pin("OUT4", 5, -1),
    pin("OUT3", 5, -3),
    pin("OUT2", 5, -5),
    pin("OUT1", 5, -7),
];

/// 74HC4051 pins: the common pin, the address, enable and supplies on the
/// left, the eight channels on the right.
pub const HC4051_PINS: &[PinDef] = &[
    pin("Z", -5, -7),
    pin("S0", -5, -3),
    pin("S1", -5, -1),
    pin("S2", -5, 1),
    pin("/E", -5, 3),
    pin("VCC", -5, 7),
    pin("GND", -5, 9),
    pin("VEE", -5, 11),
    pin("Y0", 5, -7),
    pin("Y1", 5, -5),
    pin("Y2", 5, -3),
    pin("Y3", 5, -1),
    pin("Y4", 5, 1),
    pin("Y5", 5, 3),
    pin("Y6", 5, 5),
    pin("Y7", 5, 7),
];

/// Typical on-resistance of a 74HC4051 on a 5 V supply (Ω).
pub const HC4051_DEFAULT_R_ON: f64 = 80.0;

/// The segment current of a MAX7219 with the 10 kΩ resistor that most
/// modules have (A).
pub const MAX7219_DEFAULT_CURRENT: f64 = 0.040;

const fn dio(name: &'static str, x: i32, y: i32) -> PinDef {
    PinDef {
        name,
        offset: Point::new(x, y),
        domain: PinDomain::DigitalIo,
    }
}

/// ATmega328P I/O pins in Arduino order: D0–D9 down the left side,
/// D10–D13 and A0–A5 down the right.
const MCU: &[PinDef] = &[
    dio("D0", -6, -9),
    dio("D1", -6, -7),
    dio("D2", -6, -5),
    dio("D3", -6, -3),
    dio("D4", -6, -1),
    dio("D5", -6, 1),
    dio("D6", -6, 3),
    dio("D7", -6, 5),
    dio("D8", -6, 7),
    dio("D9", -6, 9),
    dio("D10", 6, -9),
    dio("D11", 6, -7),
    dio("D12", 6, -5),
    dio("D13", 6, -3),
    dio("A0", 6, -1),
    dio("A1", 6, 1),
    dio("A2", 6, 3),
    dio("A3", 6, 5),
    dio("A4", 6, 7),
    dio("A5", 6, 9),
];
const LOGIC_LED: &[PinDef] = &[din("A", -3, 0)];

/// LED bar pins: the anodes down the left side and the cathodes down the
/// right, segment 1 at the top.
const LED_BAR: &[PinDef] = &[
    pin("A1", -4, -9),
    pin("A2", -4, -7),
    pin("A3", -4, -5),
    pin("A4", -4, -3),
    pin("A5", -4, -1),
    pin("A6", -4, 1),
    pin("A7", -4, 3),
    pin("A8", -4, 5),
    pin("A9", -4, 7),
    pin("A10", -4, 9),
    pin("K1", 4, -9),
    pin("K2", 4, -7),
    pin("K3", 4, -5),
    pin("K4", 4, -3),
    pin("K5", 4, -1),
    pin("K6", 4, 1),
    pin("K7", 4, 3),
    pin("K8", 4, 5),
    pin("K9", 4, 7),
    pin("K10", 4, 9),
];

/// 7-segment pins: a pin for each segment down the left side and the common
/// pin on the right.
const SEVEN_SEGMENT: &[PinDef] = &[
    pin("a", -6, -7),
    pin("b", -6, -5),
    pin("c", -6, -3),
    pin("d", -6, -1),
    pin("e", -6, 1),
    pin("f", -6, 3),
    pin("g", -6, 5),
    pin("dp", -6, 7),
    pin("COM", 6, 0),
];

/// An RGB LED: the three colours' pins, then the common one.
const RGB_LED: &[PinDef] = &[
    pin("R", -4, -2),
    pin("G", -4, 0),
    pin("B", -4, 2),
    pin("COM", 4, 0),
];
const RGB_CATHODE: &[(usize, usize)] = &[(0, 3), (1, 3), (2, 3)];
const RGB_ANODE: &[(usize, usize)] = &[(3, 0), (3, 1), (3, 2)];

/// The anode and cathode pin of each LED of a 7-segment display with a
/// common cathode (pin 8)...
const SEVEN_SEGMENT_CATHODE: &[(usize, usize)] = &[
    (0, 8),
    (1, 8),
    (2, 8),
    (3, 8),
    (4, 8),
    (5, 8),
    (6, 8),
    (7, 8),
];
/// ...and with a common anode.
const SEVEN_SEGMENT_ANODE: &[(usize, usize)] = &[
    (8, 0),
    (8, 1),
    (8, 2),
    (8, 3),
    (8, 4),
    (8, 5),
    (8, 6),
    (8, 7),
];

/// Four-digit display pins: the shared segment pins down the left side and
/// each digit's common pin below it.
const FOUR_DIGIT: &[PinDef] = &[
    pin("a", -17, -7),
    pin("b", -17, -5),
    pin("c", -17, -3),
    pin("d", -17, -1),
    pin("e", -17, 1),
    pin("f", -17, 3),
    pin("g", -17, 5),
    pin("dp", -17, 7),
    pin("D1", -11, 10),
    pin("D2", -4, 10),
    pin("D3", 3, 10),
    pin("D4", 10, 10),
];

/// The anode and cathode pin of each LED of a four-digit display with common
/// cathodes (pins 8 to 11), the first digit's eight first...
#[rustfmt::skip]
const FOUR_DIGIT_CATHODE: &[(usize, usize)] = &[
    (0, 8), (1, 8), (2, 8), (3, 8), (4, 8), (5, 8), (6, 8), (7, 8),
    (0, 9), (1, 9), (2, 9), (3, 9), (4, 9), (5, 9), (6, 9), (7, 9),
    (0, 10), (1, 10), (2, 10), (3, 10), (4, 10), (5, 10), (6, 10), (7, 10),
    (0, 11), (1, 11), (2, 11), (3, 11), (4, 11), (5, 11), (6, 11), (7, 11),
];
/// ...and with common anodes.
#[rustfmt::skip]
const FOUR_DIGIT_ANODE: &[(usize, usize)] = &[
    (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 6), (8, 7),
    (9, 0), (9, 1), (9, 2), (9, 3), (9, 4), (9, 5), (9, 6), (9, 7),
    (10, 0), (10, 1), (10, 2), (10, 3), (10, 4), (10, 5), (10, 6), (10, 7),
    (11, 0), (11, 1), (11, 2), (11, 3), (11, 4), (11, 5), (11, 6), (11, 7),
];

/// What each LED of a four-digit display is called: its digit and segment.
#[rustfmt::skip]
const FOUR_DIGIT_NAMES: &[&str] = &[
    "1a", "1b", "1c", "1d", "1e", "1f", "1g", "1dp",
    "2a", "2b", "2c", "2d", "2e", "2f", "2g", "2dp",
    "3a", "3b", "3c", "3d", "3e", "3f", "3g", "3dp",
    "4a", "4b", "4c", "4d", "4e", "4f", "4g", "4dp",
];

/// The anode and cathode pin of each LED of a bar display.
const LED_BAR_SEGMENTS: &[(usize, usize)] = &[
    (0, 10),
    (1, 11),
    (2, 12),
    (3, 13),
    (4, 14),
    (5, 15),
    (6, 16),
    (7, 17),
    (8, 18),
    (9, 19),
];

/// Op-amp pins in SPICE subcircuit order (in+, in-, V+, V-, out). The
/// inverting input is on top, as in most textbook drawings.
const OPAMP: &[PinDef] = &[
    pin("in+", -3, 1),
    pin("in-", -3, -1),
    pin("V+", 0, -3),
    pin("V-", 0, 3),
    pin("out", 3, 0),
];

/// 555 timer pins in package order (pin 1 to pin 8).
const TIMER555: &[PinDef] = &[
    pin("GND", -1, 6),
    pin("TRIG", -5, 2),
    pin("OUT", 5, 0),
    pin("RESET", 1, -6),
    pin("CTRL", 1, 6),
    pin("THR", -5, 0),
    pin("DIS", -5, -2),
    pin("VCC", -1, -6),
];

/// Microphone pins, both on the right; it faces left.
const MICROPHONE: &[PinDef] = &[pin("+", 3, -1), pin("-", 3, 1)];

/// Loudspeaker pins, both on the left; the cone faces right.
const SPEAKER: &[PinDef] = &[pin("+", -3, -1), pin("-", -3, 1)];

/// An antenna's one pin, below it.
const ANTENNA: &[PinDef] = &[pin("ANT", 0, 2)];
/// Earphone pins, both on the left.
const EARPHONE: &[PinDef] = &[pin("1", -3, -1), pin("2", -3, 1)];

/// 7805 pins in package order (pin 1 to pin 3).
const LM7805: &[PinDef] = &[pin("IN", -5, 0), pin("GND", 0, 4), pin("OUT", 5, 0)];
/// LM317 pins in package order (pin 1 to pin 3).
const LM317: &[PinDef] = &[pin("ADJ", 0, 4), pin("OUT", 5, 0), pin("IN", -5, 0)];

/// LM1117 pins in package order (pin 1 to pin 3).
/// The numbers of switches a DIP switch comes with here.
pub const DIP_WAYS: [u8; 2] = [4, 8];

/// A 4-way DIP switch: pins 1 to 4 down the left, 8 to 5 down the right, each
/// across from the one it switches to.
const DIP4: &[PinDef] = &[
    pin("1", -4, -3),
    pin("2", -4, -1),
    pin("3", -4, 1),
    pin("4", -4, 3),
    pin("8", 4, -3),
    pin("7", 4, -1),
    pin("6", 4, 1),
    pin("5", 4, 3),
];
/// An 8-way one: pins 1 to 8 down the left, 16 to 9 down the right.
const DIP8: &[PinDef] = &[
    pin("1", -4, -7),
    pin("2", -4, -5),
    pin("3", -4, -3),
    pin("4", -4, -1),
    pin("5", -4, 1),
    pin("6", -4, 3),
    pin("7", -4, 5),
    pin("8", -4, 7),
    pin("16", 4, -7),
    pin("15", 4, -5),
    pin("14", 4, -3),
    pin("13", 4, -1),
    pin("12", 4, 1),
    pin("11", 4, 3),
    pin("10", 4, 5),
    pin("9", 4, 7),
];

const LM1117: &[PinDef] = &[pin("GND", 0, 4), pin("OUT", 5, 0), pin("IN", -5, 0)];

/// 79xx pins in package order: not the order of a 78xx.
const LM79XX: &[PinDef] = &[pin("GND", 0, 4), pin("IN", -5, 0), pin("OUT", 5, 0)];
/// LM337 pins in package order: not the order of an LM317.
const LM337: &[PinDef] = &[pin("ADJ", 0, 4), pin("IN", -5, 0), pin("OUT", 5, 0)];

// Connectors face left, their pins on the right.
const BATTERY: &[PinDef] = &[pin("+", 3, -2), pin("-", 3, 2)];
const BARREL_JACK: &[PinDef] = &[pin("+", 3, -2), pin("-", 3, 2), pin("SW", 3, 0)];
const USB_POWER: &[PinDef] = &[pin("VBUS", 3, -2), pin("GND", 3, 2)];
const TERMINAL_2: &[PinDef] = &[pin("1", 3, -1), pin("2", 3, 1)];
const TERMINAL_3: &[PinDef] = &[pin("1", 3, -2), pin("2", 3, 0), pin("3", 3, 2)];

/// The most pins a pin header has.
pub const MOST_HEADER_PINS: u8 = 40;

/// The pins of a pin header of each size, from one pin.
static HEADERS: LazyLock<Vec<Vec<PinDef>>> = LazyLock::new(|| {
    const NAMES: [&str; MOST_HEADER_PINS as usize] = [
        "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15", "16",
        "17", "18", "19", "20", "21", "22", "23", "24", "25", "26", "27", "28", "29", "30", "31",
        "32", "33", "34", "35", "36", "37", "38", "39", "40",
    ];
    (1..=i32::from(MOST_HEADER_PINS))
        .map(|size| {
            (0..size)
                .map(|i| pin(NAMES[i as usize], 3, 2 * (i - size / 2)))
                .collect()
        })
        .collect()
});

/// A logic chip of the kind that comes six or eight to a family, as opposed to
/// a gate: decoders, multiplexers and a parallel-in shift register.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LogicIc {
    /// 74HC165 8-bit parallel-load shift register.
    Hc165,
    /// 74HC138 3-to-8 line decoder.
    Hc138,
    /// CD4511 BCD to seven-segment latch and decoder.
    Cd4511,
    /// 74HC151 8-to-1 multiplexer.
    Hc151,
    /// 74HC157 quad 2-to-1 multiplexer.
    Hc157,
    /// 74HC14 hex Schmitt-trigger inverter.
    Hc14,
}

impl LogicIc {
    pub const ALL: [LogicIc; 6] = [
        Self::Hc165,
        Self::Hc138,
        Self::Cd4511,
        Self::Hc151,
        Self::Hc157,
        Self::Hc14,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Hc165 => "74HC165",
            Self::Hc138 => "74HC138",
            Self::Cd4511 => "CD4511",
            Self::Hc151 => "74HC151",
            Self::Hc157 => "74HC157",
            Self::Hc14 => "74HC14",
        }
    }

    /// What is printed on the symbol.
    pub fn marking(self) -> &'static str {
        match self {
            Self::Cd4511 => "4511",
            other => &other.name()[4..],
        }
    }

    pub fn pins(self) -> &'static [PinDef] {
        match self {
            Self::Hc165 => HC165,
            Self::Hc138 => HC138,
            Self::Cd4511 => CD4511,
            Self::Hc151 => HC151,
            Self::Hc157 => HC157,
            Self::Hc14 => HC14,
        }
    }

    /// Pins that are often left alone.
    pub fn optional_pins(self) -> &'static [usize] {
        match self {
            Self::Hc165 | Self::Hc151 => &[13],
            Self::Hc14 => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            _ => &[],
        }
    }
}

/// What a buzzer draws at its rated voltage (A).
pub const BUZZER_CURRENT: f64 = 0.03;

/// How long a fuse carries twice its rating before it blows, about (s): it
/// blows when the heat, which grows as the square of the current over its
/// rating, less what it gives up, reaches this many seconds' worth of it.
pub const FUSE_BLOW_TIME: f64 = 0.1;
/// How long a fuse takes to cool, when the current is under its rating (s).
pub const FUSE_COOL_TIME: f64 = 1.0;
/// What a blown fuse has for a resistance (Ω).
pub const FUSE_R_BLOWN: f64 = 1e9;

/// The heat in a fuse's element, as it is worked out from the current
/// through it, step by step.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FuseHeat {
    heat: f64,
    blown: bool,
}

impl FuseHeat {
    /// Take in `dt` seconds of `amps` through a fuse of `rating` amps; true
    /// if it is blown now. A blown fuse stays blown.
    pub fn add(&mut self, amps: f64, rating: f64, dt: f64) -> bool {
        if !self.blown && rating > 0.0 && dt > 0.0 {
            let ratio = (amps / rating).powi(2);
            self.heat = if ratio > 1.0 {
                self.heat + (ratio - 1.0) * dt
            } else {
                (self.heat - (1.0 - ratio) * dt * FUSE_BLOW_TIME / FUSE_COOL_TIME).max(0.0)
            };
            // Twice the rating is a ratio of 4: three parts of it are heat.
            self.blown = self.heat >= 3.0 * FUSE_BLOW_TIME;
        }
        self.blown
    }

    pub fn blown(&self) -> bool {
        self.blown
    }
}

/// The resistance of a light-dependent resistor of the GL5528 kind at 10 lux
/// (Ω).
pub const LDR_R10: f64 = 20e3;
/// How fast it falls with light: a tenth of the light doubles to five times
/// the resistance.
pub const LDR_GAMMA: f64 = 0.7;
/// The least and most it is, in bright sun and in the dark (Ω).
pub const LDR_RANGE: (f64, f64) = (100.0, 2e6);
/// The least and most light it is given (lux): moonlight to bright sun.
pub const LDR_LUX_RANGE: (f64, f64) = (0.1, 1e5);

/// The resistance of a light-dependent resistor in `lux` lux (Ω): 20 kΩ at
/// 10 lux, falling with the 0.7 power of the light, between 100 Ω and 2 MΩ.
pub fn ldr_resistance(lux: f64) -> f64 {
    let lux = if lux.is_finite() { lux.max(1e-3) } else { 10.0 };
    (LDR_R10 * (10.0 / lux).powf(LDR_GAMMA)).clamp(LDR_RANGE.0, LDR_RANGE.1)
}

/// The resistance of an NTC thermistor of `r25` ohms at 25 °C at `celsius`
/// degrees (Ω), with the material constant `beta`.
pub fn thermistor_resistance(r25: f64, beta: f64, celsius: f64) -> f64 {
    r25 * (beta * (1.0 / (celsius + 273.15) - 1.0 / 298.15)).exp()
}

/// A regulator other than the 7805 and the LM317, which have kinds of their
/// own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RegulatorPart {
    /// The LM1117 in its 3.3 V version, a low-dropout regulator.
    Lm1117x33,
    Lm7812,
    Lm7815,
    Lm7905,
    Lm7912,
    Lm7915,
    Lm337,
}

impl RegulatorPart {
    pub const ALL: [RegulatorPart; 7] = [
        Self::Lm1117x33,
        Self::Lm7812,
        Self::Lm7815,
        Self::Lm7905,
        Self::Lm7912,
        Self::Lm7915,
        Self::Lm337,
    ];

    /// The name of its SPICE subcircuit.
    pub fn name(self) -> &'static str {
        match self {
            Self::Lm1117x33 => "LM1117_3V3",
            Self::Lm7812 => "LM7812",
            Self::Lm7815 => "LM7815",
            Self::Lm7905 => "LM7905",
            Self::Lm7912 => "LM7912",
            Self::Lm7915 => "LM7915",
            Self::Lm337 => "LM337",
        }
    }

    /// What is printed on the symbol.
    pub fn marking(self) -> &'static str {
        match self {
            Self::Lm1117x33 => "1117-3.3",
            Self::Lm337 => "337",
            other => &other.name()[2..],
        }
    }
}

/// What a connector is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ConnectorForm {
    /// A battery clip or holder.
    Battery,
    /// A DC barrel jack, whose third pin is joined to the second while
    /// nothing is plugged in.
    BarrelJack,
    /// A USB socket used for its power.
    UsbPower,
    Terminal2,
    Terminal3,
    /// A pin header of 1 to [`MOST_HEADER_PINS`] pins.
    Header {
        pins: u8,
    },
}

/// What is on the other side of a connector.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Plug {
    Nothing,
    /// A DC supply, from the first pin to the second, with the resistance it
    /// has inside and the current it is made for (A).
    Supply {
        volts: f64,
        ohms: f64,
        rating: f64,
    },
    /// A resistance between the first two pins.
    Load {
        ohms: f64,
    },
    /// A supply of `volts` on each side of a middle pin: plus on pin 1,
    /// common on pin 2, minus on pin 3.
    Split {
        volts: f64,
        ohms: f64,
        rating: f64,
    },
}

/// LM386 pins in package order (pin 1 to pin 8): `G1` and `G8` set the gain
/// and `BYP` takes a capacitor that keeps supply noise out.
const LM386: &[PinDef] = &[
    pin("G1", 0, -5),
    pin("IN-", -5, -2),
    pin("IN+", -5, 2),
    pin("GND", -2, 5),
    pin("OUT", 5, 0),
    pin("VS", -2, -5),
    pin("BYP", 0, 5),
    pin("G8", 2, -5),
];

/// CD4066B pins in package order (pin 1 to pin 14): the four switches'
/// signal pins `<n>1` and `<n>2` (either way round), their control pins
/// `C<n>`, and the supplies.
pub const CD4066_PINS: &[PinDef] = &[
    pin("A1", -5, -6),
    pin("A2", -5, -4),
    pin("B2", -5, -2),
    pin("B1", -5, 0),
    pin("CB", -5, 2),
    pin("CC", -5, 4),
    pin("VSS", -5, 6),
    pin("C1", 5, 6),
    pin("C2", 5, 4),
    pin("D2", 5, 2),
    pin("D1", 5, 0),
    pin("CD", 5, -2),
    pin("CA", 5, -4),
    pin("VDD", 5, -6),
];

/// The four switches of a CD4066B as `(signal pin, signal pin, control
/// pin)` indices into [`CD4066_PINS`].
pub const CD4066_SWITCHES: [(usize, usize, usize); 4] =
    [(0, 1, 12), (3, 2, 4), (7, 8, 5), (10, 9, 11)];

/// Typical on-resistance of the CD4066B at 25 °C (Ω) for supplies of 5 V,
/// 10 V and 15 V (TI data sheet SCHS051J).
pub const CD4066_R_ON: [(f64, f64); 3] = [(5.0, 470.0), (10.0, 180.0), (15.0, 125.0)];

/// Default on-resistance of a placed CD4066B: the 10 V figure (Ω).
pub const CD4066_DEFAULT_R_ON: f64 = 180.0;

const CONTROLLED: &[PinDef] = &[
    pin("out+", 2, -2),
    pin("out-", 2, 2),
    pin("ctrl+", -2, -2),
    pin("ctrl-", -2, 2),
];

/// The function of a two-input logic gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GateOp {
    And,
    Or,
    Nand,
    Nor,
    Xor,
    Xnor,
}

impl GateOp {
    pub const ALL: [GateOp; 6] = [
        GateOp::And,
        GateOp::Or,
        GateOp::Nand,
        GateOp::Nor,
        GateOp::Xor,
        GateOp::Xnor,
    ];

    pub fn name(self) -> &'static str {
        match self {
            GateOp::And => "AND",
            GateOp::Or => "OR",
            GateOp::Nand => "NAND",
            GateOp::Nor => "NOR",
            GateOp::Xor => "XOR",
            GateOp::Xnor => "XNOR",
        }
    }
}

/// Default propagation delay of logic parts (s).
pub const DEFAULT_LOGIC_DELAY: f64 = 10e-9;

fn default_logic_delay() -> f64 {
    DEFAULT_LOGIC_DELAY
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Polarity {
    /// NPN for BJTs, N-channel for MOSFETs.
    N,
    /// PNP for BJTs, P-channel for MOSFETs.
    P,
}

/// Time-domain behaviour of an independent source. Parameters follow SPICE
/// conventions so import/export is lossless.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Waveform {
    Dc(f64),
    Sine {
        offset: f64,
        amplitude: f64,
        frequency: f64,
        #[serde(default)]
        delay: f64,
        #[serde(default)]
        damping: f64,
        /// Phase in degrees.
        #[serde(default)]
        phase: f64,
    },
    Pulse {
        v1: f64,
        v2: f64,
        delay: f64,
        rise: f64,
        fall: f64,
        width: f64,
        period: f64,
    },
    /// Piecewise linear: (time, value) pairs, times ascending.
    Pwl(Vec<(f64, f64)>),
}

impl Waveform {
    /// Value at time `t` (seconds).
    pub fn value_at(&self, t: f64) -> f64 {
        match self {
            Waveform::Dc(v) => *v,
            Waveform::Sine {
                offset,
                amplitude,
                frequency,
                delay,
                damping,
                phase,
            } => {
                let ph = phase.to_radians();
                if t < *delay {
                    offset + amplitude * ph.sin()
                } else {
                    let td = t - delay;
                    offset
                        + amplitude
                            * (-td * damping).exp()
                            * (std::f64::consts::TAU * frequency * td + ph).sin()
                }
            }
            Waveform::Pulse {
                v1,
                v2,
                delay,
                rise,
                fall,
                width,
                period,
            } => {
                if t < *delay {
                    return *v1;
                }
                let mut tp = t - delay;
                if *period > 0.0 {
                    tp %= period;
                }
                if tp < *rise {
                    v1 + (v2 - v1) * if *rise > 0.0 { tp / rise } else { 1.0 }
                } else if tp < rise + width {
                    *v2
                } else if tp < rise + width + fall {
                    v2 + (v1 - v2)
                        * if *fall > 0.0 {
                            (tp - rise - width) / fall
                        } else {
                            1.0
                        }
                } else {
                    *v1
                }
            }
            Waveform::Pwl(points) => match points.as_slice() {
                [] => 0.0,
                [first, ..] if t <= first.0 => first.1,
                [.., last] if t >= last.0 => last.1,
                _ => {
                    let i = points.partition_point(|(pt, _)| *pt <= t);
                    let (t0, v0) = points[i - 1];
                    let (t1, v1) = points[i];
                    if t1 > t0 {
                        v0 + (v1 - v0) * (t - t0) / (t1 - t0)
                    } else {
                        v1
                    }
                }
            },
        }
    }

    /// The value used for the DC operating point (t = 0).
    pub fn dc_value(&self) -> f64 {
        self.value_at(0.0)
    }
}

/// The colour of an LED, which also decides how much voltage it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LedColour {
    Red,
    Yellow,
    Green,
    Blue,
    White,
}

impl LedColour {
    pub const ALL: [LedColour; 5] = [
        LedColour::Red,
        LedColour::Yellow,
        LedColour::Green,
        LedColour::Blue,
        LedColour::White,
    ];

    pub fn name(self) -> &'static str {
        match self {
            LedColour::Red => "red",
            LedColour::Yellow => "yellow",
            LedColour::Green => "green",
            LedColour::Blue => "blue",
            LedColour::White => "white",
        }
    }

    /// The voltage across a typical LED of this colour at 10 mA.
    pub fn forward_voltage(self) -> f64 {
        match self {
            LedColour::Red => 1.9,
            LedColour::Yellow => 2.0,
            LedColour::Green => 2.1,
            LedColour::Blue => 3.0,
            LedColour::White => 3.1,
        }
    }

    /// A usual series resistor from 5 V, for about 15 mA.
    pub fn resistor_from_5v(self) -> f64 {
        match self {
            LedColour::Red | LedColour::Yellow | LedColour::Green => 220.0,
            LedColour::Blue | LedColour::White => 150.0,
        }
    }

    /// The diode model that behaves like this LED.
    pub fn model(self) -> DeviceModel {
        // Ideality and series resistance; the saturation current follows from
        // the voltage wanted at 10 mA (at 27 °C).
        let (n, rs) = match self {
            LedColour::Red | LedColour::Yellow => (2.0, 5.0),
            LedColour::Green => (2.0, 8.0),
            LedColour::Blue | LedColour::White => (3.5, 10.0),
        };
        const CURRENT: f64 = 0.010;
        const THERMAL: f64 = 0.025_865;
        let junction = self.forward_voltage() - CURRENT * rs;
        let is = CURRENT / ((junction / (n * THERMAL)).exp() - 1.0);
        let name = format!("DUNBREC_LED_{}", self.name().to_ascii_uppercase());
        DeviceModel::new(name, ModelKind::Diode)
            .with("IS", is)
            .with("N", n)
            .with("RS", rs)
    }
}

/// Which end of its LEDs a display joins together on its common pin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CommonPin {
    /// The cathodes: the common pin goes to ground, and a segment lights
    /// when its pin is driven high.
    Cathode,
    /// The anodes: the common pin goes to the supply, and a segment lights
    /// when its pin is pulled low.
    Anode,
}

impl CommonPin {
    pub const ALL: [CommonPin; 2] = [CommonPin::Cathode, CommonPin::Anode];

    pub fn name(self) -> &'static str {
        match self {
            CommonPin::Cathode => "common cathode",
            CommonPin::Anode => "common anode",
        }
    }
}

/// What a component is, plus its electrical parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ComponentKind {
    Ground,
    /// Joins every wire that passes through its point, so two crossing
    /// wires become one net. It has no electrical effect of its own and no
    /// designator; drawn as a dot.
    Junction,
    Resistor {
        resistance: f64,
    },
    Capacitor {
        capacitance: f64,
        #[serde(default)]
        initial_voltage: Option<f64>,
    },
    Inductor {
        inductance: f64,
        #[serde(default)]
        initial_current: Option<f64>,
        /// Resistance of its wire (Ω), which sets how sharply it tunes.
        #[serde(default)]
        resistance: f64,
    },
    /// A capacitor turned by a knob, from `minimum` farads to `maximum`.
    VariableCapacitor {
        minimum: f64,
        maximum: f64,
        /// Where the knob is, from 0 (least) to 1 (most).
        setting: f64,
    },
    /// A long wire aerial, with the stations it picks up. Its other end is
    /// ground. See [`ANTENNA_CAPACITANCE`].
    Antenna {
        stations: Vec<Station>,
    },
    /// A crystal (piezo) earphone: its capacitance, with next to no current
    /// through it.
    Earphone {
        capacitance: f64,
    },
    /// Holds V(+) - V(-) at the waveform value.
    VoltageSource {
        waveform: Waveform,
    },
    /// Drives the waveform value as a current from `in` through the source to
    /// `out`, i.e. out of the `out` pin into the circuit.
    CurrentSource {
        waveform: Waveform,
    },
    Diode {
        model: String,
    },
    Bjt {
        polarity: Polarity,
        model: String,
    },
    Mosfet {
        polarity: Polarity,
        model: String,
    },
    /// A junction FET: `N` is an N-channel part, which conducts with the
    /// gate at the source and is pinched off by taking it below.
    Jfet {
        polarity: Polarity,
        model: String,
    },
    /// Two-terminal switch. A `momentary` one is a push button: it only
    /// leaves its resting state (`closed`) while held down.
    Switch {
        closed: bool,
        r_on: f64,
        r_off: f64,
        #[serde(default)]
        momentary: bool,
    },
    /// Multi-contact switch (see [`SwitchForm`]); `thrown` is the actuated
    /// position.
    MultiSwitch {
        form: SwitchForm,
        thrown: bool,
        r_on: f64,
        r_off: f64,
    },
    /// A DIP switch: `ways` separate on/off switches in one package, the ones
    /// whose bit is set in `closed` (the first is bit 0) closed. Pin `k` is
    /// joined to the pin across from it, where the part has `ways * 2` pins
    /// numbered round the package. See [`DIP_WAYS`].
    DipSwitch {
        ways: u8,
        closed: u8,
        r_on: f64,
        r_off: f64,
    },
    /// An electromagnetic relay: a coil, electrically separate from one or
    /// two changeover contacts that move when enough current flows in it,
    /// either way round. See [`ComponentKind::relay`].
    Relay {
        form: RelayForm,
        /// The voltage the coil is sold for (V). A label: the coil behaves
        /// as the values below say.
        coil_voltage: f64,
        /// Resistance of the coil's wire (Ω).
        coil_resistance: f64,
        /// Inductance of the coil (H).
        coil_inductance: f64,
        /// The contacts move over once the coil's current reaches what this
        /// voltage drives through its resistance (V)...
        pull_in: f64,
        /// ...and fall back once it is down to what this one does (V).
        drop_out: f64,
        /// How long the contacts take to move over (s)...
        operate_time: f64,
        /// ...and to fall back (s).
        release_time: f64,
    },
    /// Total resistance between A and B; `wiper` is 0.0 (at A) to 1.0 (at B).
    Potentiometer {
        resistance: f64,
        wiper: f64,
    },
    /// A primary and a secondary winding on one core, simulated as coupled
    /// inductors: it passes changing signals only, and the core never
    /// saturates. See [`ComponentKind::windings`].
    Transformer {
        /// Primary turns for each turn of the whole secondary: above one
        /// steps the voltage down.
        ratio: f64,
        /// Inductance of the primary with the secondary open (H).
        primary_inductance: f64,
        /// How much of one winding's magnetic field links the other, above 0
        /// and at most 1.
        coupling: f64,
        /// Resistance of the primary's wire (Ω).
        primary_resistance: f64,
        /// Resistance of the whole secondary's wire (Ω).
        secondary_resistance: f64,
        /// Whether the middle of the secondary is brought out to a pin.
        #[serde(default)]
        centre_tapped: bool,
    },
    /// Voltage-controlled voltage source: V(out+, out-) = gain * V(ctrl+, ctrl-).
    Vcvs {
        gain: f64,
    },
    /// Voltage-controlled current source: a current gm * V(ctrl+, ctrl-) flows
    /// from out+ through the source to out- (SPICE `G` convention).
    Vccs {
        transconductance: f64,
    },
    /// Current-controlled voltage source: V(out) = r * I(ctrl+ -> ctrl-).
    /// The control port is a zero-volt current sensor.
    Ccvs {
        transresistance: f64,
    },
    /// Current-controlled current source: a current gain * I(ctrl+ -> ctrl-)
    /// flows from out+ through the source to out- (SPICE `F` convention).
    /// The control port is a zero-volt current sensor.
    Cccs {
        gain: f64,
    },

    // ---- Integrated circuits ----
    /// Operational amplifier simulated by a built-in macromodel; `part`
    /// names it (see [`OPAMP_PARTS`]).
    OpAmp {
        part: String,
    },
    /// NE555 timer: threshold and trigger comparators on an internal
    /// divider, a set/reset latch, a discharge switch and an output stage.
    Timer555,
    /// TLC555 timer: the CMOS 555, from 2 to 15 V, whose output reaches both
    /// supplies.
    Tlc555,
    /// LM393 comparator, one of the two in the chip, with the pins of an
    /// op-amp. Its output only pulls down to V−.
    Lm393,
    /// LM386 audio power amplifier, on a single supply, with a gain of 20
    /// that parts on pins 1 and 8 raise to as much as 200.
    Lm386,
    /// 7805 voltage regulator: 5 V from 7 V or more, up to about 1.5 A.
    Lm7805,
    /// LM317 adjustable regulator: its output is 1.25 V above its adjustment
    /// pin.
    Lm317,
    /// The other regulators.
    Regulator {
        part: RegulatorPart,
    },
    /// An aluminium electrolytic capacitor: its first pin is the positive
    /// one, and it is made for no more than `rating` volts.
    Electrolytic {
        capacitance: f64,
        rating: f64,
        #[serde(default)]
        initial_voltage: Option<f64>,
    },
    /// A connector to the world outside the circuit.
    Connector {
        form: ConnectorForm,
        plug: Plug,
    },
    /// CD4066B quad bilateral switch. Each of its four switches joins its
    /// two signal pins, in either direction, while its control pin is high
    /// (above half the supply). `r_on` is the closed resistance, which on
    /// the real chip depends on the supply (see [`CD4066_R_ON`]).
    Cd4066 {
        r_on: f64,
    },

    /// 74HC4051 analog multiplexer: while /E is low, joins Z to the one of
    /// Y0 to Y7 that S0 to S2 name, with `r_on` ohms.
    Hc4051 {
        r_on: f64,
    },
    /// ULN2003: seven Darlington switches to ground, each with a diode to
    /// COM for what a coil gives back.
    Uln2003,
    /// MAX7219 driver of up to eight common-cathode digits, told what to show
    /// over three wires. `segment_current` is the peak current of a lit
    /// segment, which a resistor sets on the real chip.
    Max7219 {
        segment_current: f64,
    },

    // ---- Digital parts (5 V CMOS-style logic) ----
    /// 74HC595 8-bit shift register with an output latch.
    Hc595,
    /// A decoder, multiplexer or shift register of the 74HC family.
    LogicIc {
        part: LogicIc,
    },
    /// Two-input gate; output Y changes `delay` seconds after an input.
    Gate {
        op: GateOp,
        #[serde(default = "default_logic_delay")]
        delay: f64,
    },
    Inverter {
        #[serde(default = "default_logic_delay")]
        delay: f64,
    },
    /// Rising-edge D flip-flop with complementary outputs; starts with Q = 0.
    DFlipFlop {
        #[serde(default = "default_logic_delay")]
        delay: f64,
    },
    /// 4-bit binary counter advancing on each rising clock edge.
    Counter4 {
        #[serde(default = "default_logic_delay")]
        delay: f64,
    },
    /// Square-wave logic source: low, then high for the `duty` fraction at
    /// the end of each period (first rising edge at (1 − duty)/f).
    Clock {
        frequency: f64,
        duty: f64,
    },
    /// A constant logic level; double-click to flip.
    LogicSwitch {
        high: bool,
    },
    /// Lights up when its input is high.
    LogicLed,

    // ---- Sound ----
    /// A loudspeaker: the resistance of its voice coil, `impedance` ohms as
    /// it is sold, in series with the coil's small inductance
    /// ([`SPEAKER_COIL`]).
    Speaker {
        impedance: f64,
    },

    /// An electret microphone, powered through a resistor: it draws
    /// [`MICROPHONE_CURRENT`], and its sound is a sine wave of `amplitude`
    /// amps peak at `frequency` hertz on top of that.
    Microphone {
        amplitude: f64,
        frequency: f64,
    },

    /// An opto-coupler: an infrared LED lighting a phototransistor, with no
    /// electrical connection between them. Pins A, K (the LED), C, E (the
    /// transistor).
    OptoCoupler {
        /// Current transfer ratio: output current over LED current while the
        /// transistor is not saturated; 1.0 is 100 %.
        ratio: f64,
    },

    /// A light-dependent resistor: its resistance falls as the light on it,
    /// `lux`, rises. See [`ldr_resistance`].
    Ldr {
        lux: f64,
    },
    /// A filament lamp rated `voltage` volts at `current` amps: a resistor
    /// of its hot resistance.
    Lamp {
        voltage: f64,
        current: f64,
    },
    /// A buzzer rated `voltage` volts, drawing [`BUZZER_CURRENT`] there.
    Buzzer {
        voltage: f64,
    },
    /// A brushed DC motor, held still: its winding's resistance and inductance.
    DcMotor {
        resistance: f64,
        inductance: f64,
    },
    /// An NTC thermistor: `r25` ohms at 25 °C, falling as it warms with the
    /// material constant `beta` (K). It is as warm as the circuit is; see
    /// [`thermistor_resistance`].
    Thermistor {
        r25: f64,
        beta: f64,
    },
    /// A fuse rated `rating` amps, with `r_on` ohms of resistance while it
    /// is whole. In a running circuit it blows when it has carried too much
    /// for too long (see [`FuseHeat`]), and then never conducts again.
    Fuse {
        rating: f64,
        r_on: f64,
    },

    /// A silicon controlled rectifier (thyristor): blocks both ways until a
    /// pulse of current into the gate turns it on from anode to cathode, and
    /// then conducts until its current falls below the holding current.
    /// Pins A, K, G.
    Scr,
    /// A triac: an AC switch of two thyristors back to back. Blocks both
    /// ways until a pulse into the gate of the same sign as MT2 (relative to
    /// MT1) turns it on, and conducts until its current falls below the
    /// holding current. Pins MT1, MT2, G.
    Triac,
    /// Four diodes in a bridge: AC1 and AC2 take the alternating current,
    /// + and - give the rectified one.
    BridgeRectifier,
    /// TL431 adjustable shunt regulator: current flows from K to A as needed
    /// to hold REF at 2.495 V. Pins REF, A, K.
    Tl431,
    /// A part the user made from a SPICE subcircuit.
    Subcircuit(std::sync::Arc<crate::subcircuit::Subcircuit>),

    // ---- Lights ----
    /// A light-emitting diode: a real one, which needs a resistor in series
    /// and shines according to its current.
    Led {
        colour: LedColour,
    },
    /// A bar display of ten LEDs in one package, all one colour, each with
    /// its own anode and cathode pins.
    LedBar {
        colour: LedColour,
    },
    /// Four digits like [`SevenSegment`](Self::SevenSegment) in one package.
    /// Each segment pin serves all four, and each digit has its own common
    /// pin, so a circuit lights one digit at a time, quickly enough that all
    /// of them seem lit.
    FourDigit {
        colour: LedColour,
        common: CommonPin,
    },
    /// A red, a green and a blue LED in one package, sharing one common pin.
    /// Pins R, G, B and COM.
    RgbLed {
        common: CommonPin,
    },
    /// A one-digit display of seven bar-shaped LEDs, `a` to `g`, and a
    /// decimal point, `dp`, all one colour and sharing one common pin.
    SevenSegment {
        colour: LedColour,
        common: CommonPin,
    },

    // ---- Microcontrollers ----
    /// A microcontroller running firmware from `firmware`: the
    /// path of an Intel HEX file (relative to the schematic's folder, or
    /// absolute) or `builtin:<name>`. Powered at 5 V implicitly.
    Mcu {
        firmware: String,
        /// Clock frequency (Hz); must match what the firmware was built for.
        #[serde(default = "default_mcu_clock")]
        clock: f64,
        /// Which chip it is. Not written for the ATmega328P, so that such a
        /// circuit is saved as before there was a choice.
        #[serde(default, skip_serializing_if = "Chip::is_default")]
        chip: Chip,
    },
}

/// A microcontroller Dunbrec can emulate. Both have the same pins and
/// peripherals, and differ in how much memory they hold.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Chip {
    /// As on the Arduino Uno and Nano.
    #[default]
    Atmega328p,
    /// As on older Nanos, the Diecimila and some Pro Minis.
    Atmega168,
}

impl Chip {
    pub const ALL: [Chip; 2] = [Chip::Atmega328p, Chip::Atmega168];

    pub fn name(self) -> &'static str {
        match self {
            Chip::Atmega328p => "ATmega328P",
            Chip::Atmega168 => "ATmega168",
        }
    }

    /// Program memory (bytes).
    pub fn flash_bytes(self) -> usize {
        match self {
            Chip::Atmega328p => 32 * 1024,
            Chip::Atmega168 => 16 * 1024,
        }
    }

    /// Working memory (bytes).
    pub fn sram_bytes(self) -> usize {
        match self {
            Chip::Atmega328p => 2048,
            Chip::Atmega168 => 1024,
        }
    }

    /// The last address of working memory, which starts at 0x100.
    pub fn ramend(self) -> u16 {
        0x100 + self.sram_bytes() as u16 - 1
    }

    pub fn is_default(&self) -> bool {
        *self == Chip::default()
    }
}

/// The highest frequency of a logic clock, a microcontroller's clock or a
/// radio station (Hz): far above anything the models are good for, and low
/// enough that the simulator's steps in time still add up.
pub const MAX_FREQUENCY: f64 = 100e6;

/// The most stations an antenna can have.
pub const MAX_STATIONS: usize = 8;

/// An amplitude-modulated radio station as an [`ComponentKind::Antenna`]
/// receives it: a carrier whose strength follows a steady tone.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// Carrier frequency (Hz).
    pub frequency: f64,
    /// Peak voltage of the carrier with no sound (V).
    pub amplitude: f64,
    /// Frequency of the tone it broadcasts (Hz).
    pub tone: f64,
    /// How far the tone swings the carrier's strength, from 0 to 1.
    pub depth: f64,
}

impl Station {
    /// The voltage it induces at time `t`.
    pub fn value_at(&self, t: f64) -> f64 {
        let tau = std::f64::consts::TAU;
        let strength = 1.0 + self.depth * (tau * self.tone * t).sin();
        self.amplitude * strength * (tau * self.frequency * t).sin()
    }
}

/// The stations a new antenna picks up, across the medium wave band, each with
/// a tone of its own.
pub const STATIONS: [Station; 3] = [
    Station {
        frequency: 600e3,
        amplitude: 0.2,
        tone: 300.0,
        depth: 0.8,
    },
    Station {
        frequency: 850e3,
        amplitude: 0.2,
        tone: 500.0,
        depth: 0.8,
    },
    Station {
        frequency: 1200e3,
        amplitude: 0.2,
        tone: 800.0,
        depth: 0.8,
    },
];

/// What an antenna looks like to a circuit: the voltage the stations induce,
/// behind this resistance (Ω) and the capacitance of the wire (F), the
/// figures usual for a long wire on the medium wave band.
pub const ANTENNA_RESISTANCE: f64 = 25.0;
pub const ANTENNA_CAPACITANCE: f64 = 200e-12;
/// The leak from an antenna to ground, which takes its static charge (Ω).
pub const ANTENNA_LEAK: f64 = 10e6;
/// The leak through a crystal earphone (Ω).
pub const EARPHONE_LEAK: f64 = 10e6;
/// The capacitance of a new crystal earphone (F).
pub const EARPHONE_CAPACITANCE: f64 = 5e-9;

/// The resistance across a relay's coil that stands for the losses in its iron
/// and the capacitance of its winding, for each ohm of the coil. It sets how
/// high the spike is when the current is cut off with nothing else to take it:
/// about this many times the voltage that was driving the coil.
pub const RELAY_COIL_LOSS_RATIO: f64 = 100.0;

/// The two resistances of a relay coil of `resistance` ohms: that in series
/// with its inductance, and that of the losses across both. The first is a
/// little more than the coil's, so that the two come to it exactly.
pub fn relay_coil_resistances(resistance: f64) -> (f64, f64) {
    let loss = resistance * RELAY_COIL_LOSS_RATIO;
    let wire = 1.0 / (1.0 / resistance - 1.0 / loss);
    (wire, loss)
}

/// Resistance of a relay's closed contact (Ω)...
pub const RELAY_R_ON: f64 = 0.05;
/// ...and of an open one.
pub const RELAY_R_OFF: f64 = 1e9;

/// One winding of a transformer, between two of its pins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Winding {
    /// "P" for the primary, "S" for the secondary, or "S1" and "S2" for the
    /// halves of a centre-tapped one.
    pub name: &'static str,
    /// The pin at the end that is in phase with the other windings', then the
    /// other end.
    pub pins: (usize, usize),
    /// Inductance (H).
    pub inductance: f64,
    /// Resistance of its wire (Ω).
    pub resistance: f64,
}

/// Op-amps with a built-in macromodel, by part name. One placed part is one
/// amplifier, also of a chip that holds two.
pub const OPAMP_PARTS: &[&str] = &["uA741", "TL072", "NE5532", "LM358"];

/// The SPICE text of the models made from [`crate::chips`].
static TL072_SUBCKT: LazyLock<String> = LazyLock::new(|| built_subckt("TL072"));
static NE5532_SUBCKT: LazyLock<String> = LazyLock::new(|| built_subckt("NE5532"));
static LM358_SUBCKT: LazyLock<String> = LazyLock::new(|| built_subckt("LM358"));
static LM386_SUBCKT: LazyLock<String> = LazyLock::new(|| crate::chips::lm386_circuit().spice());
static LM7805_SUBCKT: LazyLock<String> = LazyLock::new(|| crate::chips::lm7805_circuit().spice());
static LM317_SUBCKT: LazyLock<String> = LazyLock::new(|| crate::chips::lm317_circuit().spice());

fn built_subckt(part: &str) -> String {
    crate::chips::opamp_circuit(part)
        .expect("a built-in op-amp")
        .spice()
}

/// SPICE subcircuit of a chip that has just the one model: (subcircuit
/// name, definition), its ports the chip's pins in order. `None` for any
/// other part.
pub fn chip_subckt(kind: &ComponentKind) -> Option<(&'static str, &'static str)> {
    static REGULATORS: LazyLock<Vec<String>> = LazyLock::new(|| {
        RegulatorPart::ALL
            .iter()
            .map(|&part| crate::chips::regulator_circuit(part).spice())
            .collect()
    });
    match kind {
        ComponentKind::Regulator { part } => {
            let i = RegulatorPart::ALL.iter().position(|p| p == part)?;
            Some((part.name(), REGULATORS[i].as_str()))
        }
        ComponentKind::Lm386 => Some(("LM386", LM386_SUBCKT.as_str())),
        ComponentKind::Lm7805 => Some(("LM7805", LM7805_SUBCKT.as_str())),
        ComponentKind::Lm317 => Some(("LM317", LM317_SUBCKT.as_str())),
        ComponentKind::Uln2003 => {
            static ULN2003: LazyLock<String> =
                LazyLock::new(|| crate::chips::uln2003_circuit().spice());
            Some(("ULN2003", ULN2003.as_str()))
        }
        ComponentKind::Scr => {
            static SCR: LazyLock<String> = LazyLock::new(|| crate::chips::scr_circuit().spice());
            Some(("SCR", SCR.as_str()))
        }
        ComponentKind::Triac => {
            static TRIAC: LazyLock<String> =
                LazyLock::new(|| crate::chips::triac_circuit().spice());
            Some(("TRIAC", TRIAC.as_str()))
        }
        ComponentKind::BridgeRectifier => {
            static BRIDGE: LazyLock<String> =
                LazyLock::new(|| crate::chips::bridge_circuit().spice());
            Some(("BRIDGE", BRIDGE.as_str()))
        }
        ComponentKind::Tl431 => {
            static TL431: LazyLock<String> =
                LazyLock::new(|| crate::chips::tl431_circuit().spice());
            Some(("TL431", TL431.as_str()))
        }
        _ => None,
    }
}

/// SPICE subcircuit of a built-in op-amp model: (subcircuit name,
/// definition). Ports: in+, in-, V+, V-, out. The simulator's uA741
/// (`dunbrec_sim::macromodel`) is a translation of its text; the others are
/// made, text and simulator model alike, from [`crate::chips`].
pub fn opamp_subckt(part: &str) -> Option<(&'static str, &'static str)> {
    match part.to_ascii_lowercase().as_str() {
        "ua741" | "741" | "lm741" => Some(("UA741", UA741_SUBCKT)),
        "tl072" | "tl071" | "tl074" => Some(("TL072", TL072_SUBCKT.as_str())),
        "ne5532" | "ne5532a" | "sa5532" => Some(("NE5532", NE5532_SUBCKT.as_str())),
        "lm358" | "lm358a" | "lm158" | "lm258" | "lm2904" | "lm324" => {
            Some(("LM358", LM358_SUBCKT.as_str()))
        }
        _ => None,
    }
}

/// The Boyle macromodel of the uA741, as in the PSpice library.
const UA741_SUBCKT: &str = "\
* uA741 operational amplifier (Boyle macromodel)
* connections: in+ in- V+ V- out
.subckt UA741 1 2 3 4 5
c1 11 12 8.661E-12
c2 6 7 30.00E-12
dc 5 53 dx
de 54 5 dx
dlp 90 91 dx
dln 92 90 dx
dp 4 3 dx
egnd 99 0 poly(2) (3,0) (4,0) 0 .5 .5
fb 7 99 poly(5) vb vc ve vlp vln 0 10.61E6 -10E6 10E6 10E6 -10E6
ga 6 0 11 12 188.5E-6
gcm 0 6 10 99 5.961E-9
iee 10 4 dc 15.16E-6
hlim 90 0 vlim 1K
q1 11 2 13 qx
q2 12 1 14 qx
r2 6 9 100.0E3
rc1 3 11 5.305E3
rc2 3 12 5.305E3
re1 13 10 1.836E3
re2 14 10 1.836E3
ree 10 99 13.19E6
ro1 8 5 50
ro2 7 99 100
rp 3 4 18.16E3
vb 9 0 dc 0
vc 3 53 dc 1
ve 54 4 dc 1
vlim 7 8 dc 0
vlp 91 0 dc 40
vln 0 92 dc 40
.model dx D(Is=800.0E-18 Rs=1)
.model qx NPN(Is=800.0E-18 Bf=93.75)
.ends UA741
";

/// What a powered electret microphone draws with no sound (A), and so the
/// most its signal can be.
pub const MICROPHONE_CURRENT: f64 = 0.4e-3;

/// The impedances loudspeakers are commonly sold with (Ω).
pub const SPEAKER_IMPEDANCES: [f64; 3] = [4.0, 8.0, 16.0];
/// A voice coil's inductance for each ohm of its impedance (H/Ω): 0.2 mH at
/// 8 Ω, which begins to count above about 6 kHz.
pub const SPEAKER_COIL: f64 = 25e-6;

/// Clock of an Arduino Uno (Hz).
pub const DEFAULT_MCU_CLOCK: f64 = 16e6;

fn default_mcu_clock() -> f64 {
    DEFAULT_MCU_CLOCK
}

/// The contact arrangement of a [`ComponentKind::MultiSwitch`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SwitchForm {
    /// Single pole, double throw: the common pin goes to throw 1, or to
    /// throw 2 when thrown.
    Spdt,
    /// Double pole, single throw: two contacts that close together.
    Dpst,
    /// Double pole, double throw: two changeover contacts that move together.
    Dpdt,
}

impl SwitchForm {
    pub const ALL: [SwitchForm; 3] = [SwitchForm::Spdt, SwitchForm::Dpst, SwitchForm::Dpdt];

    pub fn name(self) -> &'static str {
        match self {
            SwitchForm::Spdt => "SPDT",
            SwitchForm::Dpst => "DPST",
            SwitchForm::Dpdt => "DPDT",
        }
    }

    /// The contacts as `(pin, pin, closed_when_thrown)`: the contact joins
    /// the two pins when `thrown` equals the third element.
    pub fn contacts(self) -> &'static [(usize, usize, bool)] {
        match self {
            SwitchForm::Spdt => &[(0, 1, false), (0, 2, true)],
            SwitchForm::Dpst => &[(0, 1, true), (2, 3, true)],
            SwitchForm::Dpdt => &[(0, 1, false), (0, 2, true), (3, 4, false), (3, 5, true)],
        }
    }
}

/// The contacts of a [`ComponentKind::Relay`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RelayForm {
    /// One changeover contact: COM goes to NC, or to NO while pulled in.
    Spdt,
    /// Two changeover contacts that move together.
    Dpdt,
}

impl RelayForm {
    pub const ALL: [RelayForm; 2] = [RelayForm::Spdt, RelayForm::Dpdt];

    pub fn name(self) -> &'static str {
        self.switch().name()
    }

    /// The switch whose contacts are arranged the same way.
    fn switch(self) -> SwitchForm {
        match self {
            RelayForm::Spdt => SwitchForm::Spdt,
            RelayForm::Dpdt => SwitchForm::Dpdt,
        }
    }

    /// The contacts as `(pin, pin, closed_when_pulled_in)`, the pins counted
    /// as in [`ComponentKind::pins`], after the coil's two.
    pub fn contacts(self) -> impl Iterator<Item = (usize, usize, bool)> {
        self.switch()
            .contacts()
            .iter()
            .map(|&(a, b, when)| (a + RELAY_COIL_PINS, b + RELAY_COIL_PINS, when))
    }
}

/// A relay's coil is its first two pins.
const RELAY_COIL_PINS: usize = 2;

/// The coil voltages relays are commonly sold for, with the resistance (Ω)
/// and inductance (H) of each coil. The resistances are those of the common
/// 0.36 W relay modules; the inductances are typical figures.
pub const RELAY_COILS: [(f64, f64, f64); 3] =
    [(5.0, 70.0, 0.1), (12.0, 400.0, 0.57), (24.0, 1600.0, 2.3)];

/// The part of its coil voltage at which a new relay pulls in, and the part
/// at which it drops out again.
const RELAY_THRESHOLDS: (f64, f64) = (0.75, 0.1);
/// How long a new relay's contacts take to move over and to fall back (s).
const RELAY_TIMES: (f64, f64) = (7e-3, 5e-3);

impl ComponentKind {
    /// A variable capacitor of the kind made for medium wave radios, turned
    /// to the middle.
    pub fn variable_capacitor() -> ComponentKind {
        ComponentKind::VariableCapacitor {
            minimum: 15e-12,
            maximum: 365e-12,
            setting: 0.5,
        }
    }

    /// An antenna picking up the [`STATIONS`].
    pub fn antenna() -> ComponentKind {
        ComponentKind::Antenna {
            stations: STATIONS.to_vec(),
        }
    }

    /// The resistance of a lamp or a buzzer as it is lit or sounding (Ω);
    /// `None` for any other part.
    pub fn load_resistance(&self) -> Option<f64> {
        match *self {
            ComponentKind::Lamp { voltage, current } => Some(voltage / current),
            ComponentKind::Buzzer { voltage } => Some(voltage / BUZZER_CURRENT),
            _ => None,
        }
    }

    /// The resistance of a light-dependent resistor or thermistor, as it is in
    /// the light or at the temperature `celsius` given (Ω); `None` for any
    /// other part.
    pub fn sensor_resistance(&self, celsius: f64) -> Option<f64> {
        match *self {
            ComponentKind::Ldr { lux } => Some(ldr_resistance(lux)),
            ComponentKind::Thermistor { r25, beta } => {
                Some(thermistor_resistance(r25, beta, celsius))
            }
            _ => None,
        }
    }

    /// The capacitance of a variable capacitor where its knob is (F); `None`
    /// for any other part.
    pub fn variable_capacitance(&self) -> Option<f64> {
        match *self {
            ComponentKind::VariableCapacitor {
                minimum,
                maximum,
                setting,
            } => Some(minimum + (maximum - minimum) * setting),
            _ => None,
        }
    }

    /// A relay with the usual values for a coil of `coil_voltage` volts: the
    /// nearest of [`RELAY_COILS`], scaled to the voltage asked for at the
    /// same power.
    ///
    /// # Panics
    ///
    /// Never: there is always a coil to be nearest.
    pub fn relay(form: RelayForm, coil_voltage: f64) -> ComponentKind {
        let &(volts, ohms, henries) = RELAY_COILS
            .iter()
            .min_by(|a, b| {
                (a.0 - coil_voltage)
                    .abs()
                    .total_cmp(&(b.0 - coil_voltage).abs())
            })
            .expect("there are coils");
        let scale = (coil_voltage / volts).powi(2);
        ComponentKind::Relay {
            form,
            coil_voltage,
            coil_resistance: ohms * scale,
            coil_inductance: henries * scale,
            pull_in: RELAY_THRESHOLDS.0 * coil_voltage,
            drop_out: RELAY_THRESHOLDS.1 * coil_voltage,
            operate_time: RELAY_TIMES.0,
            release_time: RELAY_TIMES.1,
        }
    }

    pub fn pins(&self) -> &'static [PinDef] {
        match self {
            ComponentKind::Ground => GROUND,
            ComponentKind::Junction => JUNCTION,
            ComponentKind::Resistor { .. }
            | ComponentKind::Capacitor { .. }
            | ComponentKind::Inductor { .. }
            | ComponentKind::VariableCapacitor { .. }
            | ComponentKind::Ldr { .. }
            | ComponentKind::Thermistor { .. }
            | ComponentKind::Fuse { .. }
            | ComponentKind::Lamp { .. }
            | ComponentKind::Buzzer { .. }
            | ComponentKind::DcMotor { .. }
            | ComponentKind::Switch { .. } => TWO_TERMINAL,
            ComponentKind::Antenna { .. } => ANTENNA,
            ComponentKind::Earphone { .. } => EARPHONE,
            ComponentKind::VoltageSource { .. } => VOLTAGE_SOURCE,
            ComponentKind::CurrentSource { .. } => CURRENT_SOURCE,
            ComponentKind::Diode { .. } | ComponentKind::Led { .. } => DIODE,
            ComponentKind::Scr => SCR,
            ComponentKind::Triac => TRIAC,
            ComponentKind::BridgeRectifier => BRIDGE,
            ComponentKind::Tl431 => TL431,
            ComponentKind::Subcircuit(part) => part.pins(),
            ComponentKind::Bjt { .. } => BJT,
            ComponentKind::Mosfet { .. } | ComponentKind::Jfet { .. } => MOSFET,
            ComponentKind::MultiSwitch { form, .. } => match form {
                SwitchForm::Spdt => SPDT,
                SwitchForm::Dpst => DPST,
                SwitchForm::Dpdt => DPDT,
            },
            ComponentKind::DipSwitch { ways: 4, .. } => DIP4,
            ComponentKind::DipSwitch { .. } => DIP8,
            ComponentKind::Potentiometer { .. } => POT,
            ComponentKind::Relay { form, .. } => match form {
                RelayForm::Spdt => RELAY_SPDT,
                RelayForm::Dpdt => RELAY_DPDT,
            },
            ComponentKind::Transformer {
                centre_tapped: false,
                ..
            } => TRANSFORMER,
            ComponentKind::Transformer { .. } => TRANSFORMER_CT,
            ComponentKind::OptoCoupler { .. } => OPTO,
            ComponentKind::Vcvs { .. }
            | ComponentKind::Vccs { .. }
            | ComponentKind::Ccvs { .. }
            | ComponentKind::Cccs { .. } => CONTROLLED,
            ComponentKind::Gate { .. } => GATE2,
            ComponentKind::Inverter { .. } => INVERTER,
            ComponentKind::DFlipFlop { .. } => DFF,
            ComponentKind::Counter4 { .. } => COUNTER4,
            ComponentKind::Hc595 => HC595,
            ComponentKind::LogicIc { part } => part.pins(),
            ComponentKind::Max7219 { .. } => MAX7219,
            ComponentKind::Uln2003 => ULN2003,
            ComponentKind::Hc4051 { .. } => HC4051_PINS,
            ComponentKind::Clock { .. } | ComponentKind::LogicSwitch { .. } => LOGIC_SOURCE,
            ComponentKind::LogicLed => LOGIC_LED,
            ComponentKind::LedBar { .. } => LED_BAR,
            ComponentKind::SevenSegment { .. } => SEVEN_SEGMENT,
            ComponentKind::RgbLed { .. } => RGB_LED,
            ComponentKind::FourDigit { .. } => FOUR_DIGIT,
            ComponentKind::Mcu { .. } => MCU,
            ComponentKind::OpAmp { .. } | ComponentKind::Lm393 => OPAMP,
            ComponentKind::Timer555 | ComponentKind::Tlc555 => TIMER555,
            ComponentKind::Lm386 => LM386,
            ComponentKind::Lm7805 => LM7805,
            ComponentKind::Lm317 => LM317,
            ComponentKind::Regulator { part } => match part {
                RegulatorPart::Lm7812 | RegulatorPart::Lm7815 => LM7805,
                RegulatorPart::Lm7905 | RegulatorPart::Lm7912 | RegulatorPart::Lm7915 => LM79XX,
                RegulatorPart::Lm337 => LM337,
                RegulatorPart::Lm1117x33 => LM1117,
            },
            ComponentKind::Electrolytic { .. } => TWO_TERMINAL,
            ComponentKind::Connector { form, .. } => match form {
                ConnectorForm::Battery => BATTERY,
                ConnectorForm::BarrelJack => BARREL_JACK,
                ConnectorForm::UsbPower => USB_POWER,
                ConnectorForm::Terminal2 => TERMINAL_2,
                ConnectorForm::Terminal3 => TERMINAL_3,
                ConnectorForm::Header { pins } => {
                    &HEADERS[usize::from((*pins).clamp(1, MOST_HEADER_PINS) - 1)]
                }
            },
            ComponentKind::Speaker { .. } => SPEAKER,
            ComponentKind::Microphone { .. } => MICROPHONE,
            ComponentKind::Cd4066 { .. } => CD4066_PINS,
        }
    }

    /// Conventional designator prefix ("R", "C", "Q", ...). Ground has none.
    pub fn designator_prefix(&self) -> &'static str {
        match self {
            ComponentKind::Ground | ComponentKind::Junction => "",
            ComponentKind::Resistor { .. } => "R",
            ComponentKind::Ldr { .. } => "LDR",
            ComponentKind::Lamp { .. } => "LA",
            ComponentKind::Buzzer { .. } => "BZ",
            ComponentKind::DcMotor { .. } => "M",
            ComponentKind::Thermistor { .. } => "RT",
            ComponentKind::Fuse { .. } => "FU",
            ComponentKind::Capacitor { .. }
            | ComponentKind::VariableCapacitor { .. }
            | ComponentKind::Electrolytic { .. } => "C",
            ComponentKind::Connector { .. } => "J",
            ComponentKind::Antenna { .. } => "ANT",
            ComponentKind::Earphone { .. } => "EP",
            ComponentKind::Inductor { .. } => "L",
            ComponentKind::VoltageSource { .. } => "V",
            ComponentKind::CurrentSource { .. } => "I",
            ComponentKind::Diode { .. } => "D",
            ComponentKind::Scr | ComponentKind::Triac => "Q",
            ComponentKind::BridgeRectifier => "BR",
            ComponentKind::Tl431 | ComponentKind::Subcircuit(_) => "U",
            ComponentKind::Bjt { .. } => "Q",
            ComponentKind::Mosfet { .. } => "M",
            ComponentKind::Jfet { .. } => "J",
            ComponentKind::Switch { .. } | ComponentKind::MultiSwitch { .. } => "S",
            ComponentKind::DipSwitch { .. } => "SW",
            ComponentKind::Potentiometer { .. } => "RV",
            ComponentKind::Relay { .. } => "K",
            ComponentKind::Transformer { .. } => "T",
            ComponentKind::OptoCoupler { .. } => "U",
            ComponentKind::Speaker { .. } => "LS",
            ComponentKind::Microphone { .. } => "MK",
            ComponentKind::Vcvs { .. } => "E",
            ComponentKind::Vccs { .. } => "G",
            ComponentKind::Ccvs { .. } => "H",
            ComponentKind::Cccs { .. } => "F",
            ComponentKind::Gate { .. }
            | ComponentKind::Inverter { .. }
            | ComponentKind::DFlipFlop { .. }
            | ComponentKind::Counter4 { .. }
            | ComponentKind::Mcu { .. }
            | ComponentKind::OpAmp { .. }
            | ComponentKind::Timer555
            | ComponentKind::Tlc555
            | ComponentKind::Lm393
            | ComponentKind::Lm386
            | ComponentKind::Lm7805
            | ComponentKind::Lm317
            | ComponentKind::Regulator { .. }
            | ComponentKind::Cd4066 { .. }
            | ComponentKind::Hc595
            | ComponentKind::LogicIc { .. }
            | ComponentKind::Max7219 { .. }
            | ComponentKind::Uln2003
            | ComponentKind::Hc4051 { .. } => "U",
            ComponentKind::Clock { .. } => "CLK",
            ComponentKind::LogicSwitch { .. } => "SW",
            ComponentKind::LogicLed | ComponentKind::Led { .. } => "LED",
            ComponentKind::RgbLed { .. } => "LED",
            ComponentKind::LedBar { .. }
            | ComponentKind::SevenSegment { .. }
            | ComponentKind::FourDigit { .. } => "DS",
        }
    }

    /// For a display made of several real LEDs: their colour, and the anode
    /// and cathode pin of each, in order. Such a part has no single current
    /// through it; each of its LEDs has its own.
    pub fn led_segments(&self) -> Option<(LedColour, &'static [(usize, usize)])> {
        match self {
            ComponentKind::LedBar { colour } => Some((*colour, LED_BAR_SEGMENTS)),
            ComponentKind::RgbLed { common } => Some((
                LedColour::Red,
                match common {
                    CommonPin::Cathode => RGB_CATHODE,
                    CommonPin::Anode => RGB_ANODE,
                },
            )),
            ComponentKind::SevenSegment { colour, common } => Some((
                *colour,
                match common {
                    CommonPin::Cathode => SEVEN_SEGMENT_CATHODE,
                    CommonPin::Anode => SEVEN_SEGMENT_ANODE,
                },
            )),
            ComponentKind::FourDigit { colour, common } => Some((
                *colour,
                match common {
                    CommonPin::Cathode => FOUR_DIGIT_CATHODE,
                    CommonPin::Anode => FOUR_DIGIT_ANODE,
                },
            )),
            _ => None,
        }
    }

    /// The colour of LED `segment` of a display: that of the display, except
    /// in an RGB LED, whose LEDs are red, green and blue.
    pub fn segment_colour(&self, segment: usize) -> Option<LedColour> {
        let (colour, _) = self.led_segments()?;
        Some(match self {
            ComponentKind::RgbLed { .. } => {
                [LedColour::Red, LedColour::Green, LedColour::Blue][segment.min(2)]
            }
            _ => colour,
        })
    }

    /// How many digits of seven segments and a point a display has: none for
    /// anything else. Its LEDs are numbered eight to a digit, `a` first.
    pub fn digit_count(&self) -> usize {
        match self {
            ComponentKind::SevenSegment { .. } => 1,
            ComponentKind::FourDigit { .. } => 4,
            _ => 0,
        }
    }

    /// What LED `segment` (from 0) of a display is called: "1" to "10" on a
    /// bar, "a" to "g" and "dp" on a digit, and the digit before that ("2a")
    /// where there are four.
    pub fn segment_name(&self, segment: usize) -> &'static str {
        const NUMBERS: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
        const LETTERS: [&str; 8] = ["a", "b", "c", "d", "e", "f", "g", "dp"];
        const COLOURS: [&str; 3] = ["R", "G", "B"];
        let names: &[&str] = match self {
            ComponentKind::RgbLed { .. } => &COLOURS,
            ComponentKind::SevenSegment { .. } => &LETTERS,
            ComponentKind::FourDigit { .. } => FOUR_DIGIT_NAMES,
            _ => &NUMBERS,
        };
        names.get(segment).copied().unwrap_or("?")
    }

    /// Pins that are commonly left unconnected, so that nothing is said when
    /// they are: a digit's decimal point, and a transformer's centre tap.
    pub fn optional_pins(&self) -> &'static [usize] {
        match self {
            ComponentKind::Connector {
                form: ConnectorForm::BarrelJack,
                ..
            } => &[2],
            ComponentKind::SevenSegment { .. } | ComponentKind::FourDigit { .. } => &[7],
            // The feed to a next chip, a diodes' common that only coils
            // need, and the digits a 4-digit display leaves over.
            ComponentKind::Hc595 => &[13],
            ComponentKind::LogicIc { part } => part.optional_pins(),
            ComponentKind::Max7219 { .. } => &[3, 8, 9, 10, 11],
            ComponentKind::Uln2003 => &[8],
            ComponentKind::Transformer {
                centre_tapped: true,
                ..
            } => &[3],
            _ => &[],
        }
    }

    /// A transformer of everyday values, which works from mains frequencies up
    /// to audio ones: 10:1 down, 10 H primary.
    pub fn transformer(centre_tapped: bool) -> ComponentKind {
        ComponentKind::Transformer {
            ratio: 10.0,
            primary_inductance: 10.0,
            coupling: 0.999,
            // Not zero, so that a voltage source may drive the primary.
            primary_resistance: 10.0,
            secondary_resistance: 0.1,
            centre_tapped,
        }
    }

    /// The windings of a transformer, the primary first; none for any other
    /// part. Inductance goes with the square of the turns, so each half of a
    /// centre-tapped secondary has a quarter of the whole's, and half its
    /// resistance.
    pub fn windings(&self) -> Vec<Winding> {
        let &ComponentKind::Transformer {
            ratio,
            primary_inductance,
            primary_resistance,
            secondary_resistance,
            centre_tapped,
            ..
        } = self
        else {
            return Vec::new();
        };
        let winding = |name, pins, inductance, resistance| Winding {
            name,
            pins,
            inductance,
            resistance,
        };
        let primary = winding("P", (0, 1), primary_inductance, primary_resistance);
        let secondary = primary_inductance / (ratio * ratio);
        if centre_tapped {
            let (l, r) = (secondary / 4.0, secondary_resistance / 2.0);
            vec![
                primary,
                winding("S1", (2, 3), l, r),
                winding("S2", (3, 4), l, r),
            ]
        } else {
            vec![
                primary,
                winding("S", (2, 3), secondary, secondary_resistance),
            ]
        }
    }

    /// True for logic parts and microcontrollers, which are simulated by
    /// event-driven engines and meet the analog circuit at their pins.
    pub fn is_digital(&self) -> bool {
        matches!(
            self,
            ComponentKind::Gate { .. }
                | ComponentKind::Inverter { .. }
                | ComponentKind::DFlipFlop { .. }
                | ComponentKind::Counter4 { .. }
                | ComponentKind::Clock { .. }
                | ComponentKind::LogicSwitch { .. }
                | ComponentKind::LogicLed
                | ComponentKind::Mcu { .. }
                | ComponentKind::Hc595
                | ComponentKind::LogicIc { .. }
                | ComponentKind::Max7219 { .. }
        )
    }

    /// Name of the device model this component refers to, if any.
    pub fn model_name(&self) -> Option<&str> {
        match self {
            ComponentKind::Diode { model }
            | ComponentKind::Bjt { model, .. }
            | ComponentKind::Mosfet { model, .. }
            | ComponentKind::Jfet { model, .. } => Some(model),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub id: ComponentId,
    /// Reference designator, e.g. "R1". Empty for ground symbols.
    pub designator: String,
    pub kind: ComponentKind,
    pub position: Point,
    #[serde(default)]
    pub rotation: Rotation,
    /// Mirror across the vertical axis, applied before rotation.
    #[serde(default)]
    pub mirrored: bool,
}

impl Component {
    /// Transform a local offset into schematic coordinates.
    pub fn transform(&self, offset: Point) -> Point {
        let m = if self.mirrored {
            Point::new(-offset.x, offset.y)
        } else {
            offset
        };
        self.position + self.rotation.apply(m)
    }

    /// Absolute positions of all pins, in [`ComponentKind::pins`] order.
    pub fn pin_positions(&self) -> impl Iterator<Item = (&'static PinDef, Point)> + '_ {
        self.kind
            .pins()
            .iter()
            .map(move |p| (p, self.transform(p.offset)))
    }
}

/// Parts, wires and labels gathered under a name. When collapsed the drawing
/// shows one box in their place; the circuit itself does not change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    #[serde(default)]
    pub components: Vec<ComponentId>,
    #[serde(default)]
    pub wires: Vec<WireId>,
    #[serde(default)]
    pub labels: Vec<LabelId>,
    #[serde(default)]
    pub collapsed: bool,
}

/// A straight wire segment. Wires connect at their endpoints; an endpoint (or
/// pin, or label) touching the middle of a wire forms a T-junction. Two wires
/// that merely cross are *not* connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wire {
    pub id: WireId,
    pub a: Point,
    pub b: Point,
}

impl Wire {
    /// True if `p` lies strictly between the endpoints of this wire.
    pub fn contains_interior(&self, p: Point) -> bool {
        if p == self.a || p == self.b || self.a == self.b {
            return false;
        }
        let (d, e) = (self.b - self.a, p - self.a);
        let cross = i64::from(d.x) * i64::from(e.y) - i64::from(d.y) * i64::from(e.x);
        if cross != 0 {
            return false;
        }
        let dot = i64::from(d.x) * i64::from(e.x) + i64::from(d.y) * i64::from(e.y);
        let len2 = i64::from(d.x) * i64::from(d.x) + i64::from(d.y) * i64::from(d.y);
        dot > 0 && dot < len2
    }
}

/// A straight stretch of a bus: a line many signals are drawn as one along.
/// It joins nothing by itself. A net label standing on it is a *tap*, whose
/// name counts only on that bus. Segments that touch end to end, or end to
/// side, are one bus; segments that merely cross are not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bus {
    pub id: BusId,
    pub a: Point,
    pub b: Point,
}

impl Bus {
    /// True if `p` is anywhere on this segment, its ends included.
    pub fn contains(&self, p: Point) -> bool {
        let ends = Wire {
            id: WireId(0),
            a: self.a,
            b: self.b,
        };
        p == self.a || p == self.b || ends.contains_interior(p)
    }
}

/// A named net label. All labels with the same name are connected, except
/// taps (see [`Bus`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetLabel {
    pub id: LabelId,
    pub name: String,
    pub position: Point,
}

/// The language of a [`SourceFile`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourceLanguage {
    /// AVR assembly, built by the assembler inside Dunbrec.
    Asm,
    /// An Arduino C++ sketch, built by an external toolchain.
    Cpp,
}

/// Firmware source text saved with the schematic. A microcontroller refers
/// to one by name with the firmware reference `source:<name>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceFile {
    pub language: SourceLanguage,
    pub text: String,
}

/// Prefix of a firmware reference that names a [`SourceFile`] of the
/// schematic.
pub const SOURCE_PREFIX: &str = "source:";

/// The language of a firmware source file from its name, if the name is
/// one: `.asm` and `.s` are assembly, `.ino` and `.cpp` Arduino C++.
///
/// A source whose name is one of these is a *file*: its text lives in a
/// file of that (relative) path beside the schematic rather than inside it,
/// and a microcontroller refers to it by that path.
pub fn source_language_of(name: &str) -> Option<SourceLanguage> {
    let ext = name.trim().rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "asm" | "s" => Some(SourceLanguage::Asm),
        "ino" | "cpp" => Some(SourceLanguage::Cpp),
        _ => None,
    }
}

/// The coldest and the hottest a circuit can be set to (°C): past what
/// silicon parts are made for, but where the equations stay sane.
pub const MIN_CELSIUS: f64 = -100.0;
pub const MAX_CELSIUS: f64 = 300.0;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Schematic {
    #[serde(default)]
    pub components: Vec<Component>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub labels: Vec<NetLabel>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buses: Vec<Bus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub models: ModelLibrary,
    /// Firmware source files by name. Files saved before this field existed
    /// load with none.
    #[serde(default)]
    pub sources: BTreeMap<String, SourceFile>,
    /// The simulation speed chosen for this circuit, in simulated seconds
    /// per real second; none leaves it to the app.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    /// The temperature the circuit is simulated at (°C); none leaves it at
    /// 27 °C, the one models are given for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    /// Next id to hand out; shared by components, wires and labels.
    #[serde(default)]
    next_id: u32,
}

impl Schematic {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether what was read from a file can be trusted by the rest of the
    /// program, and if not, why: items have numbers of their own that leave
    /// room for more, stand near enough to the middle for their positions to
    /// be added and multiplied, and no antenna has more stations than can be
    /// shown.
    ///
    /// # Errors
    ///
    /// The first reason found that it cannot be trusted.
    pub fn check(&self) -> Result<(), &'static str> {
        if self
            .speed
            .is_some_and(|s| !(s.is_finite() && s > 0.0 && s <= 1e3))
        {
            return Err("the simulation speed is out of range");
        }
        if self
            .temperature
            .is_some_and(|t| !(t.is_finite() && (MIN_CELSIUS..=MAX_CELSIUS).contains(&t)))
        {
            return Err("the temperature is out of range");
        }
        let mut seen = HashSet::new();
        let ids = self
            .components
            .iter()
            .map(|c| c.id.0)
            .chain(self.wires.iter().map(|w| w.id.0))
            .chain(self.labels.iter().map(|l| l.id.0))
            .chain(self.buses.iter().map(|b| b.id.0))
            .chain(self.groups.iter().map(|g| g.id.0));
        for id in ids {
            if id >= ID_LIMIT || !seen.insert(id) {
                return Err("an item's number is repeated or out of range");
            }
        }
        if self.next_id > ID_LIMIT {
            return Err("the next item's number is out of range");
        }
        let mut points = self
            .components
            .iter()
            .map(|c| c.position)
            .chain(self.wires.iter().flat_map(|w| [w.a, w.b]))
            .chain(self.labels.iter().map(|l| l.position))
            .chain(self.buses.iter().flat_map(|b| [b.a, b.b]));
        if points.any(|p| p.x.unsigned_abs().max(p.y.unsigned_abs()) > COORDINATE_LIMIT) {
            return Err("an item is too far from the rest of the drawing");
        }
        for c in &self.components {
            if let ComponentKind::Subcircuit(part) = &c.kind {
                part.check()?;
            }
        }
        if self.components.iter().any(|c| {
            matches!(&c.kind, ComponentKind::DipSwitch { ways, .. } if !DIP_WAYS.contains(ways))
        }) {
            return Err("a DIP switch has a number of switches that there is no part for");
        }
        let crowded = |c: &Component| matches!(&c.kind, ComponentKind::Antenna { stations } if stations.len() > MAX_STATIONS);
        if self.components.iter().any(crowded) {
            return Err("an antenna has too many stations");
        }
        Ok(())
    }

    fn alloc_id(&mut self) -> u32 {
        let floor = self
            .components
            .iter()
            .map(|c| c.id.0)
            .chain(self.wires.iter().map(|w| w.id.0))
            .chain(self.labels.iter().map(|l| l.id.0))
            .chain(self.buses.iter().map(|b| b.id.0))
            .chain(self.groups.iter().map(|g| g.id.0))
            .max()
            .map_or(0, |m| m + 1);
        let id = self.next_id.max(floor);
        self.next_id = id + 1;
        id
    }

    /// Add a component, assigning the next free designator ("R1", "R2", ...).
    pub fn add_component(&mut self, kind: ComponentKind, position: Point) -> ComponentId {
        let designator = self.next_designator(kind.designator_prefix());
        self.add_component_named(kind, designator, position)
    }

    /// Add a component with an explicit designator (used by importers).
    pub fn add_component_named(
        &mut self,
        kind: ComponentKind,
        designator: impl Into<String>,
        position: Point,
    ) -> ComponentId {
        let id = ComponentId(self.alloc_id());
        self.components.push(Component {
            id,
            designator: designator.into(),
            kind,
            position,
            rotation: Rotation::R0,
            mirrored: false,
        });
        id
    }

    pub fn add_wire(&mut self, a: Point, b: Point) -> WireId {
        let id = WireId(self.alloc_id());
        self.wires.push(Wire { id, a, b });
        id
    }

    pub fn add_label(&mut self, name: impl Into<String>, position: Point) -> LabelId {
        let id = LabelId(self.alloc_id());
        self.labels.push(NetLabel {
            id,
            name: name.into(),
            position,
        });
        id
    }

    pub fn add_bus(&mut self, a: Point, b: Point) -> BusId {
        let id = BusId(self.alloc_id());
        self.buses.push(Bus { id, a, b });
        id
    }

    /// Gather the given parts, wires and labels under `name`, expanded.
    pub fn add_group(
        &mut self,
        name: &str,
        components: Vec<ComponentId>,
        wires: Vec<WireId>,
        labels: Vec<LabelId>,
    ) -> GroupId {
        let id = GroupId(self.alloc_id());
        self.groups.push(Group {
            id,
            name: name.to_string(),
            components,
            wires,
            labels,
            collapsed: false,
        });
        id
    }

    /// Forget members that are gone, and groups left empty.
    pub fn prune_groups(&mut self) {
        let (c, w, l) = (
            self.components.iter().map(|c| c.id).collect::<HashSet<_>>(),
            self.wires.iter().map(|w| w.id).collect::<HashSet<_>>(),
            self.labels.iter().map(|l| l.id).collect::<HashSet<_>>(),
        );
        for g in &mut self.groups {
            g.components.retain(|i| c.contains(i));
            g.wires.retain(|i| w.contains(i));
            g.labels.retain(|i| l.contains(i));
        }
        self.groups
            .retain(|g| !(g.components.is_empty() && g.wires.is_empty() && g.labels.is_empty()));
    }

    /// Which bus each segment belongs to, as a number shared by the segments
    /// that touch.
    pub fn bus_groups(&self) -> Vec<usize> {
        let mut group: Vec<usize> = (0..self.buses.len()).collect();
        for i in 0..self.buses.len() {
            for j in 0..i {
                let (a, b) = (&self.buses[i], &self.buses[j]);
                let touching =
                    a.contains(b.a) || a.contains(b.b) || b.contains(a.a) || b.contains(a.b);
                let (from, to) = (group[i], group[j]);
                if touching && from != to {
                    group
                        .iter_mut()
                        .filter(|g| **g == from)
                        .for_each(|g| *g = to);
                }
            }
        }
        group
    }

    /// The bus (see [`bus_groups`](Self::bus_groups)) running through `p`,
    /// which makes a label there a tap of it.
    pub fn bus_at(&self, p: Point) -> Option<usize> {
        let i = self.buses.iter().position(|b| b.contains(p))?;
        Some(self.bus_groups()[i])
    }

    pub fn component(&self, id: ComponentId) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }

    pub fn component_mut(&mut self, id: ComponentId) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.id == id)
    }

    pub fn remove_component(&mut self, id: ComponentId) -> Option<Component> {
        let i = self.components.iter().position(|c| c.id == id)?;
        Some(self.components.remove(i))
    }

    pub fn remove_wire(&mut self, id: WireId) -> Option<Wire> {
        let i = self.wires.iter().position(|w| w.id == id)?;
        Some(self.wires.remove(i))
    }

    pub fn remove_label(&mut self, id: LabelId) -> Option<NetLabel> {
        let i = self.labels.iter().position(|l| l.id == id)?;
        Some(self.labels.remove(i))
    }

    /// Lowest unused designator with the given prefix, e.g. "R3".
    pub fn next_designator(&self, prefix: &str) -> String {
        if prefix.is_empty() {
            return String::new();
        }
        let used: std::collections::HashSet<u32> = self
            .components
            .iter()
            .filter(|c| c.kind.designator_prefix() == prefix)
            .filter_map(|c| c.designator.strip_prefix(prefix)?.parse().ok())
            .collect();
        let n = (1..).find(|n| !used.contains(n)).unwrap_or(1);
        format!("{prefix}{n}")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_dip_switch_has_a_pin_across_from_each_of_its_switches() {
        for ways in DIP_WAYS {
            let kind = ComponentKind::DipSwitch {
                ways,
                closed: 0,
                r_on: 0.01,
                r_off: 1e9,
            };
            let pins = kind.pins();
            let n = usize::from(ways);
            assert_eq!(pins.len(), 2 * n);
            for k in 0..n {
                assert_eq!(pins[k].offset.y, pins[n + k].offset.y);
                assert_eq!(pins[k].offset.x, -pins[n + k].offset.x);
                // Pin numbers go round the package.
                assert_eq!(pins[n + k].name, (2 * n - k).to_string());
            }
        }
        let mut s = Schematic::new();
        s.add_component(
            ComponentKind::DipSwitch {
                ways: 5,
                closed: 0,
                r_on: 0.01,
                r_off: 1e9,
            },
            Point::new(0, 0),
        );
        assert!(s.check().is_err());
    }

    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn rotation_and_mirror() {
        let mut s = Schematic::new();
        let id = s.add_component(
            ComponentKind::Resistor { resistance: 1e3 },
            Point::new(10, 10),
        );
        let pins: Vec<Point> = s
            .component(id)
            .unwrap()
            .pin_positions()
            .map(|(_, p)| p)
            .collect();
        assert_eq!(pins, vec![Point::new(8, 10), Point::new(12, 10)]);

        let c = s.component_mut(id).unwrap();
        c.rotation = Rotation::R90;
        let pins: Vec<Point> = c.pin_positions().map(|(_, p)| p).collect();
        assert_eq!(pins, vec![Point::new(10, 8), Point::new(10, 12)]);

        c.rotation = Rotation::R0;
        c.mirrored = true;
        let pins: Vec<Point> = c.pin_positions().map(|(_, p)| p).collect();
        assert_eq!(pins, vec![Point::new(12, 10), Point::new(8, 10)]);
    }

    #[test]
    fn rotation_cycles() {
        let mut r = Rotation::R0;
        for _ in 0..4 {
            r = r.rotated_cw();
        }
        assert_eq!(r, Rotation::R0);
        assert_eq!(Rotation::R0.rotated_ccw(), Rotation::R90);
    }

    #[test]
    fn designators_fill_gaps() {
        let mut s = Schematic::new();
        let r1 = s.add_component(
            ComponentKind::Resistor { resistance: 1.0 },
            Point::default(),
        );
        s.add_component(
            ComponentKind::Resistor { resistance: 1.0 },
            Point::default(),
        );
        s.add_component(
            ComponentKind::Capacitor {
                capacitance: 1e-6,
                initial_voltage: None,
            },
            Point::default(),
        );
        s.remove_component(r1);
        assert_eq!(s.next_designator("R"), "R1");
        assert_eq!(s.next_designator("C"), "C2");
        let g = s.add_component(ComponentKind::Ground, Point::default());
        assert_eq!(s.component(g).unwrap().designator, "");
    }

    #[test]
    fn wire_interior() {
        let w = Wire {
            id: WireId(0),
            a: Point::new(0, 0),
            b: Point::new(10, 0),
        };
        assert!(w.contains_interior(Point::new(5, 0)));
        assert!(!w.contains_interior(Point::new(0, 0)));
        assert!(!w.contains_interior(Point::new(10, 0)));
        assert!(!w.contains_interior(Point::new(5, 1)));
        assert!(!w.contains_interior(Point::new(11, 0)));
    }

    #[test]
    fn waveforms() {
        let pulse = Waveform::Pulse {
            v1: 0.0,
            v2: 5.0,
            delay: 1.0,
            rise: 1.0,
            fall: 1.0,
            width: 2.0,
            period: 10.0,
        };
        assert_relative_eq!(pulse.value_at(0.5), 0.0);
        assert_relative_eq!(pulse.value_at(1.5), 2.5);
        assert_relative_eq!(pulse.value_at(3.0), 5.0);
        assert_relative_eq!(pulse.value_at(4.5), 2.5);
        assert_relative_eq!(pulse.value_at(6.0), 0.0);
        assert_relative_eq!(pulse.value_at(13.0), 5.0);

        let sine = Waveform::Sine {
            offset: 1.0,
            amplitude: 2.0,
            frequency: 1.0,
            delay: 0.0,
            damping: 0.0,
            phase: 0.0,
        };
        assert_relative_eq!(sine.value_at(0.25), 3.0, epsilon = 1e-12);
        assert_relative_eq!(sine.dc_value(), 1.0);

        let pwl = Waveform::Pwl(vec![(0.0, 0.0), (1.0, 10.0), (2.0, 10.0)]);
        assert_relative_eq!(pwl.value_at(-1.0), 0.0);
        assert_relative_eq!(pwl.value_at(0.5), 5.0);
        assert_relative_eq!(pwl.value_at(1.5), 10.0);
        assert_relative_eq!(pwl.value_at(9.0), 10.0);
    }
}
