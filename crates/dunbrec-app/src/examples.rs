//! Example schematics, added from the File menu.

use dunbrec_core::{
    ComponentId, ComponentKind as K, EARPHONE_CAPACITANCE, LedColor, LogicIc, Point, Polarity,
    RegulatorPart, RelayForm, Rotation, Schematic, Waveform,
};

use crate::library::{
    GENERIC_DIODE, GENERIC_NMOS, GENERIC_PMOS, SWITCH_R_OFF, SWITCH_R_ON, ensure_model,
};

/// The groups the examples are chosen from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Category {
    #[default]
    Basics,
    Power,
    Amplifiers,
    Timers,
    Digital,
    Microcontrollers,
    Radio,
}

impl Category {
    /// In the order they are listed.
    pub(crate) const ALL: [Category; 7] = [
        Category::Basics,
        Category::Power,
        Category::Amplifiers,
        Category::Timers,
        Category::Digital,
        Category::Microcontrollers,
        Category::Radio,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Category::Basics => "Basics",
            Category::Power => "Power supplies",
            Category::Amplifiers => "Amplifiers and audio",
            Category::Timers => "Timers and switches",
            Category::Digital => "Digital logic",
            Category::Microcontrollers => "Microcontrollers",
            Category::Radio => "Radio",
        }
    }
}

pub(crate) struct Example {
    pub name: &'static str,
    pub category: Category,
    /// What it shows, in a line.
    pub about: &'static str,
    pub build: fn() -> Schematic,
}

pub(crate) fn examples() -> &'static [Example] {
    &[
        Example {
            name: "Voltage divider",
            category: Category::Basics,
            about: "Two resistors halving 10 V",
            build: voltage_divider,
        },
        Example {
            name: "Common-emitter amplifier",
            category: Category::Amplifiers,
            about: "One transistor and the resistors that bias it",
            build: common_emitter_amplifier,
        },
        Example {
            name: "RC low-pass filter",
            category: Category::Basics,
            about: "A 1 kHz corner frequency: try the Bode plotter",
            build: rc_lowpass,
        },
        Example {
            name: "Half-wave rectifier",
            category: Category::Power,
            about: "One diode and a smoothing capacitor",
            build: half_wave_rectifier,
        },
        Example {
            name: "Zener regulator",
            category: Category::Power,
            about: "A zener holds 4.7 V from a 12 V supply",
            build: zener_regulator,
        },
        Example {
            name: "CMOS inverter",
            category: Category::Digital,
            about: "Two MOSFETs making a NOT gate: try DC transfer",
            build: cmos_inverter,
        },
        Example {
            name: "Logic gates",
            category: Category::Digital,
            about: "AND, OR and XOR gates worked by two switches",
            build: logic_gates,
        },
        Example {
            name: "Binary counter",
            category: Category::Digital,
            about: "A clock driving a 4-bit counter with an LED on each bit",
            build: binary_counter,
        },
        Example {
            name: "Arduino blink",
            category: Category::Microcontrollers,
            about: "A sketch that blinks an LED once a second",
            build: arduino_blink,
        },
        Example {
            name: "Arduino PWM fade",
            category: Category::Microcontrollers,
            about: "PWM rising and falling, smoothed into a voltage",
            build: arduino_fade,
        },
        Example {
            name: "Arduino pot, PWM and serial",
            category: Category::Microcontrollers,
            about: "A knob sets a PWM voltage and reports it over serial",
            build: arduino_pot_serial,
        },
        Example {
            name: "Op-amp inverting amplifier",
            category: Category::Amplifiers,
            about: "A 741 with a gain of -10",
            build: opamp_inverting,
        },
        Example {
            name: "555 LED blinker",
            category: Category::Timers,
            about: "Blinks an LED about once a second",
            build: timer555_blinker,
        },
        Example {
            name: "555 one-shot",
            category: Category::Timers,
            about: "One timed pulse for each press of a button",
            build: timer555_one_shot,
        },
        Example {
            name: "CD4066 gated tone",
            category: Category::Timers,
            about: "An analog switch passes a tone in bursts",
            build: gated_tone,
        },
        Example {
            name: "Transformer power supply",
            category: Category::Power,
            about: "Mains to about 14.5 V DC through a bridge",
            build: transformer_supply,
        },
        Example {
            name: "LM386 speaker amplifier",
            category: Category::Amplifiers,
            about: "A tone through a volume control to a speaker: run it to see the power",
            build: speaker_amplifier,
        },
        Example {
            name: "Microphone preamplifier",
            category: Category::Amplifiers,
            about: "A microphone through a TL072 and an LM386 to a speaker",
            build: microphone_preamplifier,
        },
        Example {
            name: "Regulated power supply",
            category: Category::Power,
            about: "Mains to a steady 5 V: transformer, bridge and 7805",
            build: regulated_supply,
        },
        Example {
            name: "Relay driver",
            category: Category::Timers,
            about: "A transistor works a relay that changes over two LEDs: run it, then \
                    double-click the switch",
            build: relay_driver,
        },
        Example {
            name: "Crystal radio",
            category: Category::Radio,
            about: "An antenna, a tuned circuit and a germanium diode: run it, and turn \
                    the variable capacitor to find the stations",
            build: crystal_radio,
        },
        Example {
            name: "Centre-tapped power supply",
            category: Category::Power,
            about: "Mains to about 15 V DC with a centre-tapped transformer and two diodes",
            build: centre_tapped_supply,
        },
        Example {
            name: "Arduino blink (ATmega168)",
            category: Category::Microcontrollers,
            about: "The same blink on the ATmega168 of older boards",
            build: atmega168_blink,
        },
        Example {
            name: "Square wave harmonics",
            category: Category::Basics,
            about: "Probe VIN and VOUT with the spectrum analyser",
            build: square_wave_harmonics,
        },
        Example {
            name: "Opto-coupler",
            category: Category::Basics,
            about: "A switch on one supply works an LED on another",
            build: opto_coupler,
        },
        Example {
            name: "Latching SCR alarm",
            category: Category::Timers,
            about: "Press START and the LED stays on until RESET: an SCR holds itself on",
            build: scr_latch,
        },
        Example {
            name: "Triac lamp dimmer",
            category: Category::Power,
            about: "A triac switches a lamp part way into each half cycle: run it, then turn the pot",
            build: triac_dimmer,
        },
        Example {
            name: "Split ±15 V power supply",
            category: Category::Power,
            about: "A centre-tapped transformer, a bridge, a 7815 and a 7915",
            build: split_supply,
        },
        Example {
            name: "Arduino counter on a 4-digit display",
            category: Category::Microcontrollers,
            about: "A MAX7219 drives the digits from three wires: run it to watch it count",
            build: arduino_counter,
        },
        Example {
            name: "74HC165 parallel to serial",
            category: Category::Digital,
            about: "Eight switches on a bus, read in at once and shifted out one bit at a \
                    time: run it, then double-click the PL switch",
            build: parallel_to_serial,
        },
        Example {
            name: "CD4511 digit counter",
            category: Category::Digital,
            about: "A counter and a CD4511 light a digit 0 to 9, blank for 10 to 15: try the \
                    LT, BI and LE switches",
            build: decoder_display,
        },
        Example {
            name: "74HC138 chaser",
            category: Category::Digital,
            about: "A counter picks one of the decoder's eight outputs: a dark LED walks along \
                    the row",
            build: decoder_chaser,
        },
        Example {
            name: "74HC14 Schmitt oscillator",
            category: Category::Timers,
            about: "One inverter, a resistor and a capacitor blink an LED about 1.4 times a \
                    second",
            build: schmitt_oscillator,
        },
        Example {
            name: "74HC151 serialiser",
            category: Category::Digital,
            about: "A counter steps a multiplexer through eight switches: their bits come out \
                    one after another",
            build: multiplexer_serialiser,
        },
        Example {
            name: "74HC157 source selector",
            category: Category::Digital,
            about: "Four LEDs show a counter or four switches, as the SEL switch says",
            build: source_selector,
        },
        Example {
            name: "Bridge rectifier supply",
            category: Category::Power,
            about: "The transformer supply again, with a bridge rectifier in place of four \
                    diodes",
            build: bridge_supply,
        },
        Example {
            name: "TL431 shunt regulator",
            category: Category::Power,
            about: "A TL431 and a divider hold 5 V from 12 V: try DC transfer on the supply",
            build: tl431_regulator,
        },
        Example {
            name: "TIP120 load switch",
            category: Category::Timers,
            about: "4 mA from a logic switch turns a 0.9 A load on through a Darlington: \
                    double-click the switch",
            build: tip120_switch,
        },
        Example {
            name: "TIP120 motor driver",
            category: Category::Power,
            about: "A 100 Hz logic clock at 30% duty drives a DC motor through a TIP120, with                     a flyback diode: scope MOTOR, then take the diode away",
            build: tip120_motor_driver,
        },
    ]
}

/// DC supply `volts` at (x, -6) with its - pin (or + pin, if `negative`)
/// grounded below and the other pin wired up to a `label` at (x, -10).
pub(crate) fn supply(s: &mut Schematic, x: i32, volts: f64, negative: bool, label: &str) {
    let rotation = if negative {
        Rotation::R180
    } else {
        Rotation::R0
    };
    let source = K::VoltageSource {
        waveform: Waveform::Dc(volts),
    };
    place(s, source, x, -6, rotation); // (x,-8) and (x,-4)
    place(s, K::Ground, x, -3, Rotation::R0);
    wire(s, &[(x, -4), (x, -3)]);
    // Longer than the stubs on the op-amp, so the voltage tag shows here.
    wire(s, &[(x, -8), (x, -10)]);
    s.add_label(label, Point::new(x, -10));
}

/// A 741 with gain -10 (10 kΩ in, 100 kΩ feedback) on ±15 V: the 0.5 V,
/// 1 kHz input comes out inverted at 5 V. Scope VIN and VOUT; raise the
/// input past 1.4 V to see the output clip near the supplies.
pub(crate) fn opamp_inverting() -> Schematic {
    let mut s = Schematic::new();
    let opamp = K::OpAmp {
        part: "uA741".into(),
    };
    // in+ (-3,1), in- (-3,-1), V+ (0,-3), V- (0,3), out (3,0).
    place(&mut s, opamp, 0, 0, Rotation::R0);
    place(&mut s, sine(0.5, 1e3), -12, 1, Rotation::R0); // (-12,-1) (-12,3)
    place(&mut s, K::Ground, -12, 4, Rotation::R0);
    place(&mut s, r(10e3), -7, -1, Rotation::R0); // (-9,-1) (-5,-1)
    place(&mut s, r(100e3), 0, -6, Rotation::R0); // (-2,-6) (2,-6)
    place(&mut s, K::Ground, -3, 2, Rotation::R0);
    place(&mut s, r(10e3), 6, 3, Rotation::R90); // (6,1) (6,5)
    place(&mut s, K::Ground, 6, 6, Rotation::R0);
    wire(&mut s, &[(-12, -1), (-9, -1)]);
    wire(&mut s, &[(-12, 3), (-12, 4)]);
    wire(&mut s, &[(-5, -1), (-3, -1)]);
    wire(&mut s, &[(-3, 1), (-3, 2)]);
    // Feedback from the output over the top to the inverting input.
    wire(&mut s, &[(-4, -1), (-4, -6), (-2, -6)]);
    wire(&mut s, &[(2, -6), (5, -6), (5, 0)]);
    wire(&mut s, &[(3, 0), (6, 0), (6, 1)]);
    wire(&mut s, &[(6, 5), (6, 6)]);
    // Supplies by name: short stubs on V+ and V-.
    wire(&mut s, &[(0, -3), (0, -4)]);
    wire(&mut s, &[(0, 3), (0, 4)]);
    s.add_label("+15V", Point::new(0, -4));
    s.add_label("-15V", Point::new(0, 4));
    supply(&mut s, 12, 15.0, false, "+15V");
    supply(&mut s, 19, 15.0, true, "-15V");
    s.add_label("VIN", Point::new(-10, -1));
    s.add_label("VOUT", Point::new(4, 0));
    s
}

/// A medium wave crystal radio. The antenna feeds a coil and variable
/// capacitor through 30 pF; a 1N34A detects, into 47 kΩ and a crystal
/// earphone. The capacitor at 0.30 is tuned to the 850 kHz station (a 500 Hz
/// tone); 0.07 finds 1200 kHz (800 Hz) and 0.70 finds 600 kHz (300 Hz).
/// Scope TANK and AUDIO.
pub(crate) fn crystal_radio() -> Schematic {
    let mut s = Schematic::new();
    // The antenna's pin is at (-18,-4).
    place(&mut s, K::antenna(), -18, -6, Rotation::R0);
    place(&mut s, c(30e-12), -9, -4, Rotation::R0); // (-11,-4) (-7,-4)
    wire(&mut s, &[(-18, -4), (-11, -4)]);
    // The tuned circuit: coil and variable capacitor from the top rail to
    // ground.
    let coil = K::Inductor {
        inductance: 240e-6,
        initial_current: None,
        resistance: 5.0,
    };
    place(&mut s, coil, -4, 0, Rotation::R90); // (-4,-2) (-4,2)
    let mut tuner = K::variable_capacitor();
    if let K::VariableCapacitor { setting, .. } = &mut tuner {
        *setting = 0.3;
    }
    place(&mut s, tuner, 2, 0, Rotation::R90); // (2,-2) (2,2)
    wire(&mut s, &[(-7, -4), (6, -4)]);
    for x in [-4, 2] {
        wire(&mut s, &[(x, -4), (x, -2)]);
        wire(&mut s, &[(x, 2), (x, 4)]);
    }
    // The detector, and what it feeds.
    let diode = K::Diode {
        model: "1N34A".into(),
    };
    place(&mut s, diode, 8, -4, Rotation::R0); // (6,-4) (10,-4)
    place(&mut s, r(47e3), 13, 0, Rotation::R90); // (13,-2) (13,2)
    let earphone = K::Earphone {
        capacitance: EARPHONE_CAPACITANCE,
    };
    place(&mut s, earphone, 21, -1, Rotation::R0); // (18,-2) (18,0)
    wire(&mut s, &[(10, -4), (18, -4), (18, -2)]);
    wire(&mut s, &[(13, -4), (13, -2)]);
    wire(&mut s, &[(13, 2), (13, 4)]);
    wire(&mut s, &[(18, 0), (18, 4)]);
    // One ground rail under it all.
    wire(&mut s, &[(-4, 4), (18, 4)]);
    place(&mut s, K::Ground, 7, 4, Rotation::R0);
    s.add_label("ANT", Point::new(-15, -4));
    s.add_label("TANK", Point::new(-2, -4));
    s.add_label("AUDIO", Point::new(15, -4));
    s
}

/// A switch turns on a 2N3904, which draws 70 mA through the coil of a 5 V
/// relay. At rest the relay's contact lights the green LED from a 12 V supply
/// of its own; pulled in, the red one. The diode across the coil takes the
/// spike when the transistor lets go: delete it, and scope COIL, to see why.
pub(crate) fn relay_driver() -> Schematic {
    let mut s = Schematic::new();
    // A1 (-3,-3), A2 (-3,3), COM (2,3), NC (0,-3), NO (4,-3).
    place(&mut s, K::relay(RelayForm::Spdt, 5.0), 0, 0, Rotation::R0);
    wire(&mut s, &[(-3, -3), (-3, -6)]);
    s.add_label("+5V", Point::new(-3, -6));
    // The diode: K (-12,-2), A (-12,2).
    let diode = K::Diode {
        model: "1N4148".into(),
    };
    place(&mut s, diode, -12, 0, Rotation::R270);
    wire(&mut s, &[(-12, -2), (-12, -4), (-3, -4)]);
    wire(&mut s, &[(-12, 2), (-12, 4), (-3, 4)]);
    // The transistor: C (-3,8), B (-7,10), E (-3,12).
    let npn = K::Bjt {
        polarity: Polarity::N,
        model: "2N3904".into(),
    };
    place(&mut s, npn, -5, 10, Rotation::R0);
    wire(&mut s, &[(-3, 3), (-3, 8)]);
    place(&mut s, K::Ground, -3, 14, Rotation::R0);
    wire(&mut s, &[(-3, 12), (-3, 14)]);
    // Its base: 1 kΩ from the switch, and 10 kΩ to ground to hold it off.
    place(&mut s, r(1e3), -13, 10, Rotation::R0); // (-15,10) (-11,10)
    wire(&mut s, &[(-11, 10), (-7, 10)]);
    place(&mut s, r(10e3), -9, 13, Rotation::R90); // (-9,11) (-9,15)
    wire(&mut s, &[(-9, 10), (-9, 11)]);
    place(&mut s, K::Ground, -9, 16, Rotation::R0);
    wire(&mut s, &[(-9, 15), (-9, 16)]);
    let switch = K::Switch {
        closed: false,
        r_on: SWITCH_R_ON,
        r_off: SWITCH_R_OFF,
        momentary: false,
    };
    place(&mut s, switch, -19, 10, Rotation::R0); // (-21,10) (-17,10)
    wire(&mut s, &[(-17, 10), (-15, 10)]);
    wire(&mut s, &[(-21, 10), (-22, 10), (-22, 8)]);
    s.add_label("+5V", Point::new(-22, 8));
    // The contacts, on a supply of their own.
    wire(&mut s, &[(2, 3), (2, 6)]);
    s.add_label("+12V", Point::new(2, 6));
    for (from, y, color) in [(0, -10, LedColor::Green), (4, -5, LedColor::Red)] {
        wire(&mut s, &[(from, -3), (from, y), (8, y)]);
        place(&mut s, r(1e3), 10, y, Rotation::R0); // (8,y) (12,y)
        place(&mut s, K::Led { color }, 16, y, Rotation::R0); // (14,y) (18,y)
        wire(&mut s, &[(12, y), (14, y)]);
        wire(&mut s, &[(18, y), (20, y), (20, y + 1)]);
        place(&mut s, K::Ground, 20, y + 1, Rotation::R0);
    }
    supply(&mut s, -26, 5.0, false, "+5V");
    supply(&mut s, 25, 12.0, false, "+12V");
    s.add_label("IN", Point::new(-16, 10));
    s.add_label("COIL", Point::new(-3, 6));
    s.add_label("NC", Point::new(2, -10));
    s.add_label("NO", Point::new(6, -5));
    s
}

/// A 440 Hz tone through a volume control into an LM386 on 9 V, which drives
/// an 8 Ω speaker through 220 µF: about 2 V at the speaker with the control
/// halfway. Closing the switch puts 10 µF between pins 1 and 8 and raises
/// the gain from 20 to 200, which clips. Run it, and scope VOUT and SPK.
pub(crate) fn speaker_amplifier() -> Schematic {
    let mut s = Schematic::new();
    // G1 (0,-5), IN- (-5,-2), IN+ (-5,2), GND (-2,5), OUT (5,0),
    // VS (-2,-5), BYP (0,5), G8 (2,-5).
    place(&mut s, K::Lm386, 0, 0, Rotation::R0);
    // The tone, and the volume control: A (-13,2), B (-13,6), W (-11,4).
    place(&mut s, sine(0.2, 440.0), -31, 4, Rotation::R0); // (-31,2) (-31,6)
    let volume = K::Potentiometer {
        resistance: 10e3,
        wiper: 0.5,
    };
    place(&mut s, volume, -13, 4, Rotation::R90);
    place(&mut s, K::Ground, -31, 7, Rotation::R0);
    place(&mut s, K::Ground, -13, 7, Rotation::R0);
    wire(&mut s, &[(-31, 2), (-13, 2)]);
    wire(&mut s, &[(-31, 6), (-31, 7)]);
    wire(&mut s, &[(-13, 6), (-13, 7)]);
    wire(&mut s, &[(-11, 4), (-6, 4), (-6, 2), (-5, 2)]);
    // The other input and the ground pin.
    place(&mut s, K::Ground, -7, -1, Rotation::R0);
    wire(&mut s, &[(-5, -2), (-7, -2), (-7, -1)]);
    place(&mut s, K::Ground, -2, 8, Rotation::R0);
    wire(&mut s, &[(-2, 5), (-2, 8)]);
    // The bypass capacitor keeps supply noise out.
    place(&mut s, c(10e-6), 4, 9, Rotation::R90); // (4,7) (4,11)
    place(&mut s, K::Ground, 4, 12, Rotation::R0);
    wire(&mut s, &[(0, 5), (0, 6), (4, 6), (4, 7)]);
    wire(&mut s, &[(4, 11), (4, 12)]);
    // The gain switch, from pin 1 to pin 8.
    place(&mut s, c(10e-6), 3, -12, Rotation::R0); // (1,-12) (5,-12)
    let gain = K::Switch {
        closed: false,
        r_on: SWITCH_R_ON,
        r_off: SWITCH_R_OFF,
        momentary: false,
    };
    place(&mut s, gain, 10, -12, Rotation::R0); // (8,-12) (12,-12)
    wire(&mut s, &[(0, -5), (0, -12), (1, -12)]);
    wire(&mut s, &[(5, -12), (8, -12)]);
    wire(&mut s, &[(12, -12), (13, -12), (13, -8), (2, -8), (2, -5)]);
    // Out through the coupling capacitor to the speaker.
    place(&mut s, c(220e-6), 10, 0, Rotation::R0); // (8,0) (12,0)
    let speaker = K::Speaker { impedance: 8.0 };
    place(&mut s, speaker, 18, 1, Rotation::R0); // + (15,0) - (15,2)
    place(&mut s, K::Ground, 15, 6, Rotation::R0);
    wire(&mut s, &[(5, 0), (8, 0)]);
    wire(&mut s, &[(12, 0), (15, 0)]);
    wire(&mut s, &[(15, 2), (15, 6)]);
    // The supply.
    wire(&mut s, &[(-2, -5), (-2, -7)]);
    s.add_label("+9V", Point::new(-2, -7));
    supply(&mut s, -16, 9.0, false, "+9V");
    s.add_label("VIN", Point::new(-25, 2));
    s.add_label("VOUT", Point::new(7, 0));
    s.add_label("SPK", Point::new(13, 0));
    s
}

/// An electret microphone hearing a 440 Hz tone, powered through 2.2 kΩ from
/// a filtered part of the 12 V supply; a TL072 amplifier of gain 11, resting
/// at half the supply; then a volume control, an LM386 and an 8 Ω speaker.
/// About 22 mV from the microphone, 240 mV after the TL072 and 2 V at the
/// speaker. Scope MIC, PRE and SPK.
pub(crate) fn microphone_preamplifier() -> Schematic {
    let mut s = Schematic::new();
    // The microphone: + (-29,3), - (-29,5).
    let microphone = K::Microphone {
        amplitude: 10e-6,
        frequency: 440.0,
    };
    place(&mut s, microphone, -32, 4, Rotation::R0);
    place(&mut s, K::Ground, -29, 6, Rotation::R0);
    wire(&mut s, &[(-29, 5), (-29, 6)]);
    wire(&mut s, &[(-29, 3), (-26, 3), (-26, 1)]);
    // Its resistor, from a supply kept quiet by 15 kΩ and 100 µF.
    place(&mut s, r(2.2e3), -26, -4, Rotation::R90); // (-26,-6) (-26,-2)
    wire(&mut s, &[(-26, -2), (-26, 1)]);
    wire(&mut s, &[(-26, -6), (-26, -9)]);
    place(&mut s, r(15e3), -30, -9, Rotation::R0); // (-32,-9) (-28,-9)
    wire(&mut s, &[(-28, -9), (-26, -9)]);
    wire(&mut s, &[(-33, -9), (-32, -9)]);
    s.add_label("+12V", Point::new(-33, -9));
    place(&mut s, c(100e-6), -20, -6, Rotation::R90); // (-20,-8) (-20,-4)
    wire(&mut s, &[(-26, -9), (-20, -9), (-20, -8)]);
    place(&mut s, K::Ground, -20, -3, Rotation::R0);
    wire(&mut s, &[(-20, -4), (-20, -3)]);
    // Into the amplifier: in+ (-3,1), in- (-3,-1), out (3,0).
    place(&mut s, c(1e-6), -18, 1, Rotation::R0); // (-20,1) (-16,1)
    wire(&mut s, &[(-26, 1), (-20, 1)]);
    wire(&mut s, &[(-16, 1), (-3, 1)]);
    let opamp = K::OpAmp {
        part: "TL072".into(),
    };
    place(&mut s, opamp, 0, 0, Rotation::R0);
    wire(&mut s, &[(0, -3), (0, -4)]);
    s.add_label("+12V", Point::new(0, -4));
    place(&mut s, K::Ground, 0, 4, Rotation::R0);
    wire(&mut s, &[(0, 3), (0, 4)]);
    // Gain 1 + 10k / 1k; the capacitor leaves it 1 for the steady voltage.
    place(&mut s, r(10e3), 0, -7, Rotation::R0); // (-2,-7) (2,-7)
    wire(&mut s, &[(-3, -1), (-4, -1), (-4, -7), (-2, -7)]);
    wire(&mut s, &[(2, -7), (5, -7), (5, 0)]);
    place(&mut s, r(1e3), -8, -7, Rotation::R0); // (-10,-7) (-6,-7)
    wire(&mut s, &[(-6, -7), (-4, -7)]);
    place(&mut s, c(10e-6), -12, -5, Rotation::R90); // (-12,-7) (-12,-3)
    wire(&mut s, &[(-12, -7), (-10, -7)]);
    place(&mut s, K::Ground, -12, -2, Rotation::R0);
    wire(&mut s, &[(-12, -3), (-12, -2)]);
    // Half the supply, for the input to rest at.
    place(&mut s, r(100e3), -8, 4, Rotation::R90); // (-8,2) (-8,6)
    wire(&mut s, &[(-8, 1), (-8, 2)]);
    wire(&mut s, &[(-8, 6), (-8, 9)]);
    place(&mut s, r(10e3), -14, 9, Rotation::R0); // (-16,9) (-12,9)
    wire(&mut s, &[(-12, 9), (-8, 9)]);
    wire(&mut s, &[(-17, 9), (-16, 9)]);
    s.add_label("+12V", Point::new(-17, 9));
    place(&mut s, r(10e3), -8, 12, Rotation::R90); // (-8,10) (-8,14)
    wire(&mut s, &[(-8, 9), (-8, 10)]);
    place(&mut s, K::Ground, -8, 15, Rotation::R0);
    wire(&mut s, &[(-8, 14), (-8, 15)]);
    place(&mut s, c(10e-6), -3, 12, Rotation::R90); // (-3,10) (-3,14)
    wire(&mut s, &[(-8, 9), (-3, 9), (-3, 10)]);
    place(&mut s, K::Ground, -3, 15, Rotation::R0);
    wire(&mut s, &[(-3, 14), (-3, 15)]);
    // The volume control: A (14,1), B (14,5), W (16,3).
    place(&mut s, c(1e-6), 10, 0, Rotation::R0); // (8,0) (12,0)
    wire(&mut s, &[(3, 0), (8, 0)]);
    wire(&mut s, &[(12, 0), (14, 0), (14, 1)]);
    let volume = K::Potentiometer {
        resistance: 10e3,
        wiper: 0.5,
    };
    place(&mut s, volume, 14, 3, Rotation::R90);
    place(&mut s, K::Ground, 14, 6, Rotation::R0);
    wire(&mut s, &[(14, 5), (14, 6)]);
    // G1 (24,-4), IN- (19,-1), IN+ (19,3), GND (22,6), OUT (29,1),
    // VS (22,-4), BYP (24,6), G8 (26,-4).
    place(&mut s, K::Lm386, 24, 1, Rotation::R0);
    wire(&mut s, &[(16, 3), (19, 3)]);
    place(&mut s, K::Ground, 18, 0, Rotation::R0);
    wire(&mut s, &[(19, -1), (18, -1), (18, 0)]);
    place(&mut s, K::Ground, 22, 8, Rotation::R0);
    wire(&mut s, &[(22, 6), (22, 8)]);
    wire(&mut s, &[(22, -4), (22, -6)]);
    s.add_label("+12V", Point::new(22, -6));
    // The gain switch, from pin 1 to pin 8: open for a gain of 20.
    place(&mut s, c(10e-6), 27, -11, Rotation::R0); // (25,-11) (29,-11)
    let gain = K::Switch {
        closed: false,
        r_on: SWITCH_R_ON,
        r_off: SWITCH_R_OFF,
        momentary: false,
    };
    place(&mut s, gain, 34, -11, Rotation::R0); // (32,-11) (36,-11)
    wire(&mut s, &[(24, -4), (24, -11), (25, -11)]);
    wire(&mut s, &[(29, -11), (32, -11)]);
    wire(
        &mut s,
        &[(36, -11), (37, -11), (37, -7), (26, -7), (26, -4)],
    );
    place(&mut s, c(10e-6), 28, 10, Rotation::R90); // (28,8) (28,12)
    wire(&mut s, &[(24, 6), (24, 7), (28, 7), (28, 8)]);
    place(&mut s, K::Ground, 28, 13, Rotation::R0);
    wire(&mut s, &[(28, 12), (28, 13)]);
    // Out to the speaker: + (39,1), - (39,3).
    place(&mut s, c(220e-6), 34, 1, Rotation::R0); // (32,1) (36,1)
    wire(&mut s, &[(29, 1), (32, 1)]);
    place(&mut s, K::Speaker { impedance: 8.0 }, 42, 2, Rotation::R0);
    wire(&mut s, &[(36, 1), (39, 1)]);
    place(&mut s, K::Ground, 39, 6, Rotation::R0);
    wire(&mut s, &[(39, 3), (39, 6)]);
    supply(&mut s, -39, 12.0, false, "+12V");
    s.add_label("MIC", Point::new(-24, 1));
    s.add_label("PRE", Point::new(6, 0));
    s.add_label("VOUT", Point::new(31, 1));
    s.add_label("SPK", Point::new(37, 1));
    s
}

/// 555 pins with the chip at the origin: GND (-1,6), TRIG (-5,2),
/// OUT (5,0), RESET (1,-6), CTRL (1,6), THR (-5,0), DIS (-5,-2), VCC (-1,-6).
/// Places the chip, a 9 V supply at x = -16, a VCC rail at y = -8 and a
/// ground rail at y = 10 (both reaching `right`), VCC and RESET tied to the
/// rail, the 10 nF CTRL decoupling capacitor, and a logic LED on OUT.
fn timer555_frame(s: &mut Schematic, right: i32) {
    place(s, K::Timer555, 0, 0, Rotation::R0);
    let source = K::VoltageSource {
        waveform: Waveform::Dc(9.0),
    };
    place(s, source, -16, 1, Rotation::R0); // (-16,-1) (-16,3)
    place(s, K::Ground, -16, 11, Rotation::R0);
    wire(s, &[(-16, -1), (-16, -8), (right, -8)]);
    wire(s, &[(-16, 3), (-16, 10), (right, 10)]);
    wire(s, &[(-16, 10), (-16, 11)]);
    wire(s, &[(-1, -6), (-1, -8)]);
    wire(s, &[(1, -6), (1, -8)]);
    wire(s, &[(-1, 6), (-1, 10)]);
    place(s, c(10e-9), 1, 8, Rotation::R90); // (1,6) (1,10) on the rail
    place(s, K::LogicLed, 10, 0, Rotation::R0); // input (7,0)
    wire(s, &[(5, 0), (7, 0)]);
    s.add_label("OUT", Point::new(6, 0));
}

/// A 555 astable: RA = 1 kΩ, RB = 68 kΩ, C = 10 µF blink the LED at about
/// 1 Hz (f = 1.44 / ((RA + 2 RB) C)), high 50.4 % of the time. Run at real
/// time to watch it; scope TIMING to see the capacitor swing between 3 V
/// and 6 V (1/3 and 2/3 of the supply).
pub(crate) fn timer555_blinker() -> Schematic {
    let mut s = Schematic::new();
    timer555_frame(&mut s, 2);
    place(&mut s, r(1e3), -10, -5, Rotation::R90); // RA (-10,-7) (-10,-3)
    place(&mut s, r(68e3), -10, 1, Rotation::R90); // RB (-10,-1) (-10,3)
    let timing = K::Capacitor {
        capacitance: 10e-6,
        initial_voltage: Some(0.0),
    };
    place(&mut s, timing, -6, 8, Rotation::R90); // (-6,6) (-6,10)
    wire(&mut s, &[(-10, -8), (-10, -7)]);
    wire(&mut s, &[(-10, -3), (-10, -2), (-5, -2)]);
    wire(&mut s, &[(-10, -2), (-10, -1)]);
    // THR and TRIG both watch the capacitor.
    wire(&mut s, &[(-10, 3), (-10, 4), (-6, 4)]);
    wire(&mut s, &[(-5, 0), (-6, 0), (-6, 6)]);
    wire(&mut s, &[(-5, 2), (-6, 2)]);
    s.add_label("DIS", Point::new(-8, -2));
    s.add_label("TIMING", Point::new(-6, 5));
    s
}

/// A 555 monostable: pressing the push button pulls TRIG low and the output
/// goes high for 1.1 RC = 1.1 s (100 kΩ, 10 µF), then low again. Click the
/// button, or hold it: held down, the output stays high until it is
/// released.
pub(crate) fn timer555_one_shot() -> Schematic {
    let mut s = Schematic::new();
    timer555_frame(&mut s, 16);
    // Timing resistor from VCC; DIS and THR on the capacitor.
    place(&mut s, r(100e3), -10, -5, Rotation::R90); // (-10,-7) (-10,-3)
    place(&mut s, c(10e-6), -10, 8, Rotation::R90); // (-10,6) (-10,10)
    wire(&mut s, &[(-10, -8), (-10, -7)]);
    wire(&mut s, &[(-10, -3), (-10, 6)]);
    wire(&mut s, &[(-5, -2), (-10, -2)]);
    wire(&mut s, &[(-5, 0), (-10, 0)]);
    // TRIG: 10 kΩ pull-up and a switch to ground, joined by the TRIG label.
    wire(&mut s, &[(-5, 2), (-7, 2)]);
    place(&mut s, r(10e3), 16, -5, Rotation::R90); // (16,-7) (16,-3)
    let button = K::Switch {
        closed: false,
        r_on: 0.1,
        r_off: 1e9,
        momentary: true,
    };
    place(&mut s, button, 16, 1, Rotation::R90); // (16,-1) (16,3)
    wire(&mut s, &[(16, -8), (16, -7)]);
    wire(&mut s, &[(16, -3), (16, -1)]);
    wire(&mut s, &[(16, 3), (16, 10)]);
    s.add_label("TRIG", Point::new(-6, 2));
    s.add_label("TRIG", Point::new(16, -2));
    s.add_label("TIMING", Point::new(-8, 0));
    s
}

/// A CD4066 analog switch gating a tone: a 1 kHz sine (4.5 V ± 2 V, inside
/// the 0–9 V supply) goes through switch A to a 10 kΩ load while a 100 Hz
/// square wave on its control pin is high, so the output is bursts of five
/// cycles with silence between. Scope TONE, GATE and OUT at 2 ms/div. The
/// other three switches are idle, with their pins and controls grounded.
pub(crate) fn gated_tone() -> Schematic {
    let mut s = Schematic::new();
    // Pins with the chip at the origin: A1 (-5,-6), A2 (-5,-4), B2 (-5,-2),
    // B1 (-5,0), CB (-5,2), CC (-5,4), VSS (-5,6), C1 (5,6), C2 (5,4),
    // D2 (5,2), D1 (5,0), CD (5,-2), CA (5,-4), VDD (5,-6).
    place(&mut s, K::Cd4066 { r_on: 180.0 }, 0, 0, Rotation::R0);
    // Left: the tone in and the load out; the idle pins to ground.
    wire(&mut s, &[(-5, -6), (-8, -6)]);
    wire(&mut s, &[(-5, -4), (-8, -4)]);
    s.add_label("TONE", Point::new(-8, -6));
    s.add_label("OUT", Point::new(-8, -4));
    for y in [-2, 0, 2, 4, 6] {
        wire(&mut s, &[(-5, y), (-7, y)]);
    }
    wire(&mut s, &[(-7, -2), (-7, 6), (-7, 7)]);
    place(&mut s, K::Ground, -7, 7, Rotation::R0);
    // Right: the supply and the gate; the idle pins to ground.
    wire(&mut s, &[(5, -6), (8, -6)]);
    wire(&mut s, &[(5, -4), (8, -4)]);
    s.add_label("VDD", Point::new(8, -6));
    s.add_label("GATE", Point::new(8, -4));
    for y in [-2, 0, 2, 4, 6] {
        wire(&mut s, &[(5, y), (7, y)]);
    }
    wire(&mut s, &[(7, -2), (7, 6), (7, 7)]);
    place(&mut s, K::Ground, 7, 7, Rotation::R0);
    // The 9 V supply.
    supply(&mut s, 14, 9.0, false, "VDD");
    // The 100 Hz gate signal.
    let gate = K::VoltageSource {
        waveform: Waveform::Pulse {
            v1: 0.0,
            v2: 9.0,
            delay: 0.0,
            rise: 1e-6,
            fall: 1e-6,
            width: 5e-3,
            period: 10e-3,
        },
    };
    place(&mut s, gate, 20, 0, Rotation::R0); // (20,-2) (20,2)
    wire(&mut s, &[(20, -2), (20, -3)]);
    s.add_label("GATE", Point::new(20, -3));
    wire(&mut s, &[(20, 2), (20, 3)]);
    place(&mut s, K::Ground, 20, 3, Rotation::R0);
    // The 1 kHz tone.
    let tone = K::VoltageSource {
        waveform: Waveform::Sine {
            offset: 4.5,
            amplitude: 2.0,
            frequency: 1e3,
            delay: 0.0,
            damping: 0.0,
            phase: 0.0,
        },
    };
    place(&mut s, tone, -16, -5, Rotation::R0); // (-16,-7) (-16,-3)
    wire(&mut s, &[(-16, -7), (-16, -8)]);
    s.add_label("TONE", Point::new(-16, -8));
    wire(&mut s, &[(-16, -3), (-16, -2)]);
    place(&mut s, K::Ground, -16, -2, Rotation::R0);
    // The load.
    place(&mut s, r(10e3), -12, 3, Rotation::R90); // (-12,1) (-12,5)
    wire(&mut s, &[(-12, 1), (-12, 0)]);
    s.add_label("OUT", Point::new(-12, 0));
    wire(&mut s, &[(-12, 5), (-12, 6)]);
    place(&mut s, K::Ground, -12, 6, Rotation::R0);
    s
}

fn mcu(program: &str) -> K {
    K::Mcu {
        firmware: format!("{}{program}", dunbrec_mcu::firmware::BUILTIN_PREFIX),
        clock: dunbrec_core::DEFAULT_MCU_CLOCK,
        chip: Default::default(),
    }
}

/// D6 → 10 kΩ → 10 µF to ground: averages the PWM into a voltage.
/// Pin D6 of an MCU at the origin is at (-6, 3).
fn pwm_filter(s: &mut Schematic) {
    place(s, r(10e3), -10, 3, Rotation::R0); // (-12,3) (-8,3)
    place(s, c(10e-6), -14, 5, Rotation::R90); // (-14,3) (-14,7)
    place(s, K::Ground, -14, 8, Rotation::R0);
    wire(s, &[(-8, 3), (-6, 3)]);
    wire(s, &[(-12, 3), (-14, 3)]);
    wire(s, &[(-14, 7), (-14, 8)]);
    s.add_label("PWM", Point::new(-7, 3));
    s.add_label("VOUT", Point::new(-13, 3));
}

/// An ATmega328P running the built-in blink program: D13 toggles every
/// 0.5 s and lights the LED. Run at real-time speed to watch it.
pub(crate) fn arduino_blink() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, mcu("blink"), 0, 0, Rotation::R0); // D13 (6,-3)
    place(&mut s, K::LogicLed, 12, -3, Rotation::R0); // input (9,-3)
    wire(&mut s, &[(6, -3), (9, -3)]);
    s.add_label("D13", Point::new(7, -3));
    s
}

/// [`arduino_blink`] with an ATmega168 as the chip.
pub(crate) fn atmega168_blink() -> Schematic {
    let mut s = arduino_blink();
    for c in &mut s.components {
        if let K::Mcu { chip, .. } = &mut c.kind {
            *chip = dunbrec_core::Chip::Atmega168;
        }
    }
    s
}

/// PWM on D6 fading up and down, smoothed by an RC filter: scope VOUT
/// to see the voltage ramp, PWM to see the duty cycle change.
pub(crate) fn arduino_fade() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, mcu("fade"), 0, 0, Rotation::R0);
    pwm_filter(&mut s);
    s
}

/// An ATmega328P counting on a 4-digit display through a MAX7219: D11 to
/// DIN, D13 to CLK and D10 to LOAD. DIG0 is the rightmost digit.
pub(crate) fn arduino_counter() -> Schematic {
    let mut s = Schematic::new();
    // D10 (-18,-19), D11 (-18,-17), D13 (-18,-13).
    place(&mut s, mcu("max7219-counter"), -24, -10, Rotation::R0);
    // DIN (-6,-17), CLK (-6,-15), LOAD (-6,-13); A to DP at x = 6 from
    // y = -17 down, DIG0 to DIG3 from y = 1.
    let driver = K::Max7219 {
        segment_current: dunbrec_core::MAX7219_DEFAULT_CURRENT,
    };
    place(&mut s, driver, 0, 0, Rotation::R0);
    wire(&mut s, &[(-18, -17), (-6, -17)]);
    wire(&mut s, &[(-18, -13), (-12, -13), (-12, -15), (-6, -15)]);
    wire(&mut s, &[(-18, -19), (-9, -19), (-9, -13), (-6, -13)]);
    // a to dp at x = 10, level with A to DP; D1 to D4 along y = 0.
    let display = K::FourDigit {
        color: LedColor::Red,
        common: dunbrec_core::CommonPin::Cathode,
    };
    place(&mut s, display, 27, -10, Rotation::R0);
    for k in 0..8 {
        wire(&mut s, &[(6, -17 + 2 * k), (10, -17 + 2 * k)]);
    }
    for (k, x) in [37, 30, 23, 16].into_iter().enumerate() {
        let y = 1 + 2 * k as i32;
        wire(&mut s, &[(6, y), (x, y), (x, 0)]);
    }
    s.add_label("DIN", Point::new(-14, -17));
    s.add_label("CLK", Point::new(-8, -15));
    s.add_label("LOAD", Point::new(-14, -19));
    // Nothing here has a ground pin, and a circuit needs the reference.
    place(&mut s, K::Ground, -24, 6, Rotation::R0);
    s
}

/// A potentiometer into A0; the firmware mirrors it as PWM on D6
/// (filtered to VOUT) and prints the reading on the serial monitor.
/// Drag the wiper while it runs.
pub(crate) fn arduino_pot_serial() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, mcu("pot-pwm-serial"), 0, 0, Rotation::R0); // A0 (6,-1)
    place(
        &mut s,
        K::Potentiometer {
            resistance: 10e3,
            wiper: 0.5,
        },
        12,
        3,
        Rotation::R270,
    ); // A (12,5) B (12,1) W (10,3)
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Dc(5.0),
        },
        18,
        3,
        Rotation::R0,
    ); // + (18,1) - (18,5)
    place(&mut s, K::Ground, 18, 6, Rotation::R0);
    wire(&mut s, &[(10, 3), (8, 3), (8, -1), (6, -1)]);
    wire(&mut s, &[(12, 1), (18, 1)]);
    wire(&mut s, &[(12, 5), (18, 5)]);
    wire(&mut s, &[(18, 5), (18, 6)]);
    s.add_label("POT", Point::new(8, 1));
    pwm_filter(&mut s);
    s
}

fn logic_gate(op: dunbrec_core::GateOp) -> K {
    K::Gate {
        op,
        delay: dunbrec_core::DEFAULT_LOGIC_DELAY,
    }
}

/// Two logic switches into AND, OR and XOR gates, each lighting an LED.
/// Double-click a switch to flip it.
pub(crate) fn logic_gates() -> Schematic {
    use dunbrec_core::GateOp;
    let mut s = Schematic::new();
    place(&mut s, K::LogicSwitch { high: true }, -10, -4, Rotation::R0); // Y (-7,-4)
    place(&mut s, K::LogicSwitch { high: false }, -10, 4, Rotation::R0); // Y (-7,4)
    // Gates: A (-3, y-1), B (-3, y+1), Y (3, y) for y = -8, 0, 8.
    for (op, y) in [(GateOp::And, -8), (GateOp::Or, 0), (GateOp::Xor, 8)] {
        place(&mut s, logic_gate(op), 0, y, Rotation::R0);
        place(&mut s, K::LogicLed, 8, y, Rotation::R0); // input (5, y)
        wire(&mut s, &[(3, y), (5, y)]);
    }
    // Input A bus at x = -5, input B bus at x = -6.
    wire(&mut s, &[(-7, -4), (-5, -4)]);
    wire(&mut s, &[(-5, -9), (-5, 7)]);
    for y in [-9, -1, 7] {
        wire(&mut s, &[(-5, y), (-3, y)]);
    }
    wire(&mut s, &[(-7, 4), (-6, 4)]);
    wire(&mut s, &[(-6, -7), (-6, 9)]);
    for y in [-7, 1, 9] {
        wire(&mut s, &[(-6, y), (-3, y)]);
    }
    s.add_label("A", Point::new(-5, -6));
    s.add_label("B", Point::new(-6, 6));
    s.add_label("AND", Point::new(4, -8));
    s.add_label("OR", Point::new(4, 0));
    s.add_label("XOR", Point::new(4, 8));
    s
}

/// A 2 Hz clock driving a 4-bit counter with an LED on each output. Run it
/// with Speed set to real time to watch it count.
pub(crate) fn binary_counter() -> Schematic {
    let mut s = Schematic::new();
    place(
        &mut s,
        K::Clock {
            frequency: 2.0,
            duty: 0.5,
        },
        -8,
        0,
        Rotation::R0,
    ); // Y (-5,0)
    place(
        &mut s,
        K::Counter4 {
            delay: dunbrec_core::DEFAULT_LOGIC_DELAY,
        },
        0,
        0,
        Rotation::R0,
    ); // CLK (-3,0)
    wire(&mut s, &[(-5, 0), (-3, 0)]);
    // Fan the outputs out to LEDs spaced well apart.
    for (i, (y, led_y)) in [(-3, -6), (-1, -2), (1, 2), (3, 6)].into_iter().enumerate() {
        place(&mut s, K::LogicLed, 12, led_y, Rotation::R0); // input (9, led_y)
        wire(&mut s, &[(3, y), (6, y), (6, led_y), (9, led_y)]);
        s.add_label(format!("Q{i}"), Point::new(8, led_y));
    }
    s.add_label("CLK", Point::new(-4, 0));
    s
}

/// A wire from `a` to `b`, with the net named `name` at `at` on it.
fn named_wire(s: &mut Schematic, a: (i32, i32), b: (i32, i32), at: (i32, i32), name: &str) {
    wire(s, &[a, b]);
    s.add_label(name, Point::new(at.0, at.1));
}

fn logic_ic(part: LogicIc) -> K {
    K::LogicIc { part }
}

/// What the 74HC165 example loads: D7 down to D0 as 1100 1101.
const PARALLEL_WORD: usize = 0b1100_1101;

/// Eight switches read in at once by a 74HC165 and sent out one bit at a
/// time at Q7, on a bus. /PL starts low, so the chip holds the switches;
/// double-click the PL switch to start shifting, and watch the bits go by.
pub(crate) fn parallel_to_serial() -> Schematic {
    parallel_to_serial_with(false, 1.0)
}

fn parallel_to_serial_with(shifting: bool, clock_hz: f64) -> Schematic {
    let mut s = Schematic::new();
    // /PL (-5,-11), CP (-5,-9), /CE (-5,-7), DS (-5,-5), D0 to D7 from
    // (-5,-3), Q7 (5,-1) and /Q7 (5,1).
    place(&mut s, logic_ic(LogicIc::Hc165), 0, 0, Rotation::R0);
    for (y, name) in [(-11, "PL"), (-9, "CLK"), (-7, "LOW"), (-5, "LOW")] {
        named_wire(&mut s, (-5, y), (-9, y), (-7, y), name);
    }
    // The controls: nothing shifts in, and /CE is low.
    place(
        &mut s,
        K::LogicSwitch { high: shifting },
        -24,
        -30,
        Rotation::R0,
    );
    named_wire(&mut s, (-21, -30), (-17, -30), (-19, -30), "PL");
    let clock = K::Clock {
        frequency: clock_hz,
        duty: 0.5,
    };
    place(&mut s, clock, -24, -26, Rotation::R0);
    named_wire(&mut s, (-21, -26), (-17, -26), (-19, -26), "CLK");
    place(
        &mut s,
        K::LogicSwitch { high: false },
        -24,
        -22,
        Rotation::R0,
    );
    named_wire(&mut s, (-21, -22), (-17, -22), (-19, -22), "LOW");
    // The eight data lines run along one bus: a switch on the left of it and
    // a pin on the right of it for each.
    s.add_bus(Point::new(-18, -11), Point::new(-18, 19));
    for k in 0..8 {
        let high = PARALLEL_WORD >> k & 1 == 1;
        let y = -10 + 4 * k;
        place(&mut s, K::LogicSwitch { high }, -30, y, Rotation::R0); // Y (-27,y)
        wire(&mut s, &[(-27, y), (-18, y)]);
        s.add_label(format!("D{k}"), Point::new(-18, y));
        let pin = -3 + 2 * k;
        wire(&mut s, &[(-5, pin), (-18, pin)]);
        s.add_label(format!("D{k}"), Point::new(-18, pin));
    }
    place(&mut s, K::LogicLed, 10, -1, Rotation::R0); // input (7,-1)
    named_wire(&mut s, (5, -1), (7, -1), (6, -1), "Q7");
    place(&mut s, K::LogicLed, 10, 3, Rotation::R0); // input (7,3)
    wire(&mut s, &[(5, 1), (6, 1), (6, 3), (7, 3)]);
    s.add_label("NQ7", Point::new(6, 2));
    s
}

/// A counter into a CD4511, which lights a digit: it counts 0 to 9, then
/// goes blank for 10 to 15. Double-click LT to light every segment, BI to
/// blank it, or LE to hold the digit while the counter runs on.
pub(crate) fn decoder_display() -> Schematic {
    decoder_display_with(2.0)
}

fn decoder_display_with(clock_hz: f64) -> Schematic {
    let mut s = Schematic::new();
    // A to D (-5,-7) to (-5,-1), /LT (-5,1), /BI (-5,3), LE (-5,5), and
    // segments a to g from (5,-7) down.
    place(&mut s, logic_ic(LogicIc::Cd4511), 0, 0, Rotation::R0);
    let clock = K::Clock {
        frequency: clock_hz,
        duty: 0.5,
    };
    place(&mut s, clock, -28, -4, Rotation::R0); // Y (-25,-4)
    let counter = K::Counter4 {
        delay: dunbrec_core::DEFAULT_LOGIC_DELAY,
    };
    place(&mut s, counter, -20, -4, Rotation::R0); // CLK (-23,-4), Q0 (-17,-7)
    wire(&mut s, &[(-25, -4), (-23, -4)]);
    for k in 0..4 {
        let y = -7 + 2 * k;
        wire(&mut s, &[(-17, y), (-5, y)]);
        s.add_label(format!("Q{k}"), Point::new(-11, y));
    }
    // Lamp test and blanking are active low, so they start high.
    for (k, (y, name, high)) in [(1, "LT", true), (3, "BI", true), (5, "LE", false)]
        .into_iter()
        .enumerate()
    {
        named_wire(&mut s, (-5, y), (-9, y), (-7, y), name);
        let source = 8 + 4 * k as i32;
        place(&mut s, K::LogicSwitch { high }, -20, source, Rotation::R0);
        named_wire(&mut s, (-17, source), (-13, source), (-15, source), name);
    }
    // The digit, with one resistor on its common pin to keep the current
    // down (a real display takes one for each segment).
    let display = K::SevenSegment {
        color: LedColor::Red,
        common: dunbrec_core::CommonPin::Cathode,
    };
    place(&mut s, display, 18, 0, Rotation::R0); // a at (12,-7), COM (24,0)
    for (k, name) in "abcdefg".chars().enumerate() {
        let y = -7 + 2 * k as i32;
        wire(&mut s, &[(5, y), (12, y)]);
        s.add_label(name.to_string(), Point::new(8, y));
    }
    place(&mut s, r(150.0), 27, 0, Rotation::R0); // (25,0) (29,0)
    wire(&mut s, &[(24, 0), (25, 0)]);
    wire(&mut s, &[(29, 0), (29, 2)]);
    place(&mut s, K::Ground, 29, 2, Rotation::R0);
    s
}

/// A counter into a 74HC138: its address picks which of the eight outputs
/// goes low, so one LED goes dark and walks along the row. The counter's top
/// bit turns the decoder off for half of every count, lighting them all.
pub(crate) fn decoder_chaser() -> Schematic {
    decoder_chaser_with(4.0)
}

fn decoder_chaser_with(clock_hz: f64) -> Schematic {
    let mut s = Schematic::new();
    // A0 (-5,-5), A1 (-5,-3), A2 (-5,-1), /E1 (-5,1), /E2 (-5,3), E3 (-5,5),
    // /Y0 to /Y7 from (5,-7).
    place(&mut s, logic_ic(LogicIc::Hc138), 0, 0, Rotation::R0);
    let clock = K::Clock {
        frequency: clock_hz,
        duty: 0.5,
    };
    place(&mut s, clock, -28, -2, Rotation::R0); // Y (-25,-2)
    let counter = K::Counter4 {
        delay: dunbrec_core::DEFAULT_LOGIC_DELAY,
    };
    place(&mut s, counter, -20, -2, Rotation::R0); // CLK (-23,-2), Q0 (-17,-5)
    wire(&mut s, &[(-25, -2), (-23, -2)]);
    // Q0 to Q2 are the address; Q3 is /E1, so it is on while Q3 is low.
    for (k, name) in ["A0", "A1", "A2", "OFF"].into_iter().enumerate() {
        let y = -5 + 2 * k as i32;
        wire(&mut s, &[(-17, y), (-5, y)]);
        s.add_label(name, Point::new(-11, y));
    }
    // /E2 low, E3 high: a switch to turn the whole decoder off.
    wire(&mut s, &[(-5, 3), (-8, 3)]);
    place(&mut s, K::Ground, -8, 3, Rotation::R0);
    place(&mut s, K::LogicSwitch { high: true }, -14, 8, Rotation::R0); // Y (-11,8)
    wire(&mut s, &[(-11, 8), (-7, 8), (-7, 5), (-5, 5)]);
    s.add_label("EN", Point::new(-9, 8));
    // The outputs run along a bus to the LEDs.
    s.add_bus(Point::new(9, -15), Point::new(9, 15));
    for k in 0..8 {
        let pin = -7 + 2 * k;
        wire(&mut s, &[(5, pin), (9, pin)]);
        s.add_label(format!("Y{k}"), Point::new(9, pin));
        let led = -14 + 4 * k;
        place(&mut s, K::LogicLed, 16, led, Rotation::R0); // input (13,led)
        wire(&mut s, &[(13, led), (9, led)]);
        s.add_label(format!("Y{k}"), Point::new(9, led));
    }
    s
}

/// A 74HC14 with a resistor and a capacitor: the output charges and
/// discharges the input through the resistor, and the Schmitt trigger turns
/// over at each end. It blinks the LED about 1.4 times a second.
pub(crate) fn schmitt_oscillator() -> Schematic {
    let mut s = Schematic::new();
    // 1A (-5,-5), 1Y (5,-5); the other five inverters are not used.
    place(&mut s, logic_ic(LogicIc::Hc14), 0, 0, Rotation::R0);
    wire(&mut s, &[(-5, -5), (-9, -5)]);
    place(&mut s, c(10e-6), -9, -3, Rotation::R90); // (-9,-5) (-9,-1)
    wire(&mut s, &[(-9, -1), (-9, 1)]);
    place(&mut s, K::Ground, -9, 1, Rotation::R0);
    // The way back from the output to the input.
    place(&mut s, r(100e3), -1, -9, Rotation::R0); // (-3,-9) (1,-9)
    wire(&mut s, &[(5, -5), (8, -5), (8, -9), (1, -9)]);
    wire(&mut s, &[(-3, -9), (-9, -9), (-9, -5)]);
    place(&mut s, K::LogicLed, 14, -5, Rotation::R0); // input (11,-5)
    named_wire(&mut s, (8, -5), (11, -5), (10, -5), "OUT");
    s.add_label("IN", Point::new(-7, -5));
    s
}

/// What the 74HC151 example's switches hold, D0 first: 1011 0010 read as
/// D7 down to D0.
const MULTIPLEXER_WORD: usize = 0b1011_0010;

/// A counter steps a 74HC151 through its eight switches, so they come out
/// at Y one after another: a parallel-to-serial converter with a gap
/// between words, because the counter's top bit turns the chip off.
pub(crate) fn multiplexer_serialiser() -> Schematic {
    multiplexer_serialiser_with(2.0)
}

fn multiplexer_serialiser_with(clock_hz: f64) -> Schematic {
    let mut s = Schematic::new();
    // S0 (-5,-11), S1 (-5,-9), S2 (-5,-7), /E (-5,-5), D0 to D7 from
    // (-5,-3), Y (5,-1) and /Y (5,1).
    place(&mut s, logic_ic(LogicIc::Hc151), 0, 0, Rotation::R0);
    let clock = K::Clock {
        frequency: clock_hz,
        duty: 0.5,
    };
    place(&mut s, clock, -28, -8, Rotation::R0); // Y (-25,-8)
    let counter = K::Counter4 {
        delay: dunbrec_core::DEFAULT_LOGIC_DELAY,
    };
    place(&mut s, counter, -20, -8, Rotation::R0); // CLK (-23,-8), Q0 (-17,-11)
    wire(&mut s, &[(-25, -8), (-23, -8)]);
    for (k, name) in ["S0", "S1", "S2", "OFF"].into_iter().enumerate() {
        let y = -11 + 2 * k as i32;
        wire(&mut s, &[(-17, y), (-5, y)]);
        s.add_label(name, Point::new(-11, y));
    }
    // The data lines come along a bus from the switches.
    s.add_bus(Point::new(-9, -4), Point::new(-9, 29));
    for k in 0..8 {
        let high = MULTIPLEXER_WORD >> k & 1 == 1;
        let y = 4 * k;
        place(&mut s, K::LogicSwitch { high }, -20, y, Rotation::R0); // Y (-17,y)
        wire(&mut s, &[(-17, y), (-9, y)]);
        s.add_label(format!("D{k}"), Point::new(-9, y));
        let pin = -3 + 2 * k;
        wire(&mut s, &[(-5, pin), (-9, pin)]);
        s.add_label(format!("D{k}"), Point::new(-9, pin));
    }
    place(&mut s, K::LogicLed, 10, -1, Rotation::R0); // input (7,-1)
    named_wire(&mut s, (5, -1), (7, -1), (6, -1), "Y");
    place(&mut s, K::LogicLed, 10, 3, Rotation::R0); // input (7,3)
    wire(&mut s, &[(5, 1), (6, 1), (6, 3), (7, 3)]);
    s.add_label("NY", Point::new(6, 2));
    s
}

/// What the 74HC157 example's switches hold: B1 to B4 as 1, 0, 1, 1.
const SELECTOR_WORD: [bool; 4] = [true, false, true, true];

/// Four LEDs show either a counter (S low) or four switches (S high): a
/// 74HC157 is four 2-way switches that move together. Double-click SEL, and
/// OFF to see /E hold all four low.
pub(crate) fn source_selector() -> Schematic {
    source_selector_with(false, 2.0)
}

fn source_selector_with(select_b: bool, clock_hz: f64) -> Schematic {
    let mut s = Schematic::new();
    // S (-5,-9), /E (-5,-7), then 1A, 1B, 2A, 2B... from (-5,-5), and
    // 1Y to 4Y from (5,-3).
    place(&mut s, logic_ic(LogicIc::Hc157), 0, 0, Rotation::R0);
    let clock = K::Clock {
        frequency: clock_hz,
        duty: 0.5,
    };
    place(&mut s, clock, -42, -12, Rotation::R0); // Y (-39,-12)
    let counter = K::Counter4 {
        delay: dunbrec_core::DEFAULT_LOGIC_DELAY,
    };
    place(&mut s, counter, -34, -12, Rotation::R0); // CLK (-37,-12), Q0 (-31,-15)
    wire(&mut s, &[(-39, -12), (-37, -12)]);
    for k in 0..4 {
        let y = -15 + 2 * k;
        named_wire(&mut s, (-31, y), (-27, y), (-29, y), &format!("A{k}"));
        // Input kA of the chip is on row -5 + 4k.
        let pin = -5 + 4 * k;
        named_wire(&mut s, (-5, pin), (-9, pin), (-7, pin), &format!("A{k}"));
        // And kB, on the row below it, comes from a switch.
        let high = SELECTOR_WORD[k as usize];
        place(&mut s, K::LogicSwitch { high }, -14, pin + 2, Rotation::R0);
        wire(&mut s, &[(-11, pin + 2), (-5, pin + 2)]);
        s.add_label(format!("B{k}"), Point::new(-8, pin + 2));
    }
    place(
        &mut s,
        K::LogicSwitch { high: select_b },
        -14,
        -14,
        Rotation::R0,
    );
    named_wire(&mut s, (-11, -14), (-7, -14), (-9, -14), "SEL");
    named_wire(&mut s, (-5, -9), (-9, -9), (-7, -9), "SEL");
    place(
        &mut s,
        K::LogicSwitch { high: false },
        -14,
        -18,
        Rotation::R0,
    );
    named_wire(&mut s, (-11, -18), (-7, -18), (-9, -18), "OFF");
    named_wire(&mut s, (-5, -7), (-9, -7), (-7, -7), "OFF");
    for k in 0..4 {
        let pin = -3 + 2 * k;
        named_wire(&mut s, (5, pin), (9, pin), (7, pin), &format!("Y{k}"));
        let led = -6 + 4 * k;
        place(&mut s, K::LogicLed, 16, led, Rotation::R0); // input (13,led)
        named_wire(&mut s, (13, led), (9, led), (11, led), &format!("Y{k}"));
    }
    s
}

fn sine(amplitude: f64, frequency: f64) -> K {
    K::VoltageSource {
        waveform: Waveform::Sine {
            offset: 0.0,
            amplitude,
            frequency,
            delay: 0.0,
            damping: 0.0,
            phase: 0.0,
        },
    }
}

/// Source on the left, a series part, then shunt parts to a ground rail:
/// the shared shape of the filter, rectifier and regulator examples.
/// `series` sits between (2,-2) and (6,-2); `shunts` are vertical at
/// x = 8, 12, ... between the top wire and the ground rail.
fn ladder(source: K, series: (K, Rotation), shunts: Vec<K>, shunt_rotation: Rotation) -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, source, 0, 0, Rotation::R0); // (0,-2) (0,2)
    place(&mut s, series.0, 4, -2, series.1); // (2,-2) (6,-2)
    let right = 8 + 4 * (shunts.len() as i32 - 1);
    for (i, k) in shunts.into_iter().enumerate() {
        place(&mut s, k, 8 + 4 * i as i32, 0, shunt_rotation); // (x,-2) (x,2)
    }
    place(&mut s, K::Ground, 4, 2, Rotation::R0);
    wire(&mut s, &[(0, -2), (2, -2)]);
    wire(&mut s, &[(6, -2), (right, -2)]);
    wire(&mut s, &[(0, 2), (right, 2)]);
    s.add_label("VIN", Point::new(1, -2));
    s.add_label("VOUT", Point::new(right - 1, -2));
    s
}

/// 1.59 kΩ and 100 nF: corner frequency 1 kHz. Try the Bode plotter.
pub(crate) fn rc_lowpass() -> Schematic {
    ladder(
        sine(1.0, 1e3),
        (r(1.59e3), Rotation::R0),
        vec![c(100e-9)],
        Rotation::R90,
    )
}

/// A 1 kHz square wave, ±1 V, and the same after a low-pass filter. On the
/// spectrum analyser VIN is odd harmonics (1.27 V at 1 kHz, a third of that
/// at 3 kHz and so on); VOUT shows the filter taking more from the higher
/// ones.
pub(crate) fn square_wave_harmonics() -> Schematic {
    ladder(
        K::VoltageSource {
            waveform: Waveform::Pulse {
                v1: -1.0,
                v2: 1.0,
                delay: 0.0,
                rise: 1e-6,
                fall: 1e-6,
                width: 499e-6,
                period: 1e-3,
            },
        },
        (r(1e3), Rotation::R0),
        vec![c(100e-9)],
        Rotation::R90,
    )
}

/// A 12 V supply lights an LED through an SCR. A short press of START puts a
/// little current into the gate, which turns the SCR on, and it stays on after
/// the button is let go. RESET shorts the SCR for a moment, which stops its
/// current and turns it off.
pub(crate) fn scr_latch() -> Schematic {
    let mut s = Schematic::new();
    let button = || K::Switch {
        closed: false,
        r_on: SWITCH_R_ON,
        r_off: SWITCH_R_OFF,
        momentary: true,
    };
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Dc(12.0),
        },
        0,
        0,
        Rotation::R0,
    ); // (0,-2) (0,2)
    wire(&mut s, &[(0, 2), (0, 5), (30, 5), (30, -8)]);
    place(&mut s, K::Ground, 0, 5, Rotation::R0);
    // The supply, a resistor and the LED, anode first, to the SCR.
    place(&mut s, r(470.0), 10, -8, Rotation::R0); // (8,-8) (12,-8)
    let red = K::Led {
        color: LedColor::Red,
    };
    place(&mut s, red, 16, -8, Rotation::R0); // A (14,-8) K (18,-8)
    place(&mut s, K::Scr, 24, -8, Rotation::R0); // A (22,-8) K (26,-8) G (25,-6)
    wire(&mut s, &[(0, -2), (0, -8), (8, -8)]);
    wire(&mut s, &[(12, -8), (14, -8)]);
    wire(&mut s, &[(18, -8), (22, -8)]);
    wire(&mut s, &[(26, -8), (30, -8)]);
    // RESET across the SCR.
    place(&mut s, button(), 24, -13, Rotation::R0); // (22,-13) (26,-13)
    wire(&mut s, &[(22, -8), (22, -13)]);
    wire(&mut s, &[(26, -13), (30, -13), (30, -8)]);
    s.add_label("ANODE", Point::new(22, -10));
    // START: from the supply through a resistor to the gate.
    place(&mut s, button(), 10, -2, Rotation::R0); // (8,-2) (12,-2)
    place(&mut s, r(4.7e3), 16, -2, Rotation::R0); // (14,-2) (18,-2)
    wire(&mut s, &[(0, -2), (8, -2)]);
    wire(&mut s, &[(12, -2), (14, -2)]);
    wire(&mut s, &[(18, -2), (25, -2), (25, -6)]);
    s
}

/// A 12 V (RMS) 50 Hz supply and a lamp, with a triac in series. Current
/// from the supply's live side through the pot and a resistor into the gate
/// turns the triac on once the supply has climbed far enough, partway into
/// each half cycle, and it stays on until the supply crosses zero. The more
/// resistance the pot adds, the later it fires and the dimmer the lamp. The
/// real thing would add a diac and a capacitor to fire later in the cycle;
/// this one only fires between about 0 and 90 degrees.
pub(crate) fn triac_dimmer() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, sine(17.0, 50.0), 0, 0, Rotation::R0); // (0,-2) (0,2)
    wire(&mut s, &[(0, 2), (0, 5), (30, 5), (30, -8)]);
    place(&mut s, K::Ground, 0, 5, Rotation::R0);
    let lamp = K::Lamp {
        voltage: 12.0,
        current: 0.5,
    };
    place(&mut s, lamp, 10, -8, Rotation::R0); // (8,-8) (12,-8)
    // Turned round, MT2 is on the left: (22,-8), MT1 (26,-8), G (23,-10).
    place(&mut s, K::Triac, 24, -8, Rotation::R180);
    wire(&mut s, &[(0, -2), (0, -8), (8, -8)]);
    wire(&mut s, &[(12, -8), (14, -8), (22, -8)]);
    wire(&mut s, &[(26, -8), (30, -8)]);
    s.add_label("LAMP", Point::new(16, -8));
    // The dimmer: the pot's A end and wiper (a variable resistor) and a
    // resistor that stops the gate being asked for too much.
    let pot = K::Potentiometer {
        resistance: 50e3,
        wiper: 0.2,
    };
    place(&mut s, pot, 16, -14, Rotation::R0); // A (14,-14) B (18,-14) W (16,-16)
    wire(&mut s, &[(14, -8), (14, -14)]);
    place(&mut s, r(2.2e3), 20, -16, Rotation::R0); // (18,-16) (22,-16)
    wire(&mut s, &[(16, -16), (18, -16), (18, -14)]); // W to B: A to W is the resistance
    wire(&mut s, &[(22, -16), (23, -16), (23, -10)]);
    s
}

/// The closed switch puts 11 mA through the opto-coupler's LED, which turns
/// on its transistor to light an LED from a 12 V supply of its own. Open the
/// switch to put it out.
/// The two sides share no wire. Voltages are read from ground, so the 12 V
/// side is given its zero through 1 MΩ, which carries next to nothing.
pub(crate) fn opto_coupler() -> Schematic {
    let mut s = Schematic::new();
    // A (-3,-2), K (-3,2), C (3,-2), E (3,2).
    place(&mut s, K::OptoCoupler { ratio: 1.0 }, 0, 0, Rotation::R0);
    let source = |volts| K::VoltageSource {
        waveform: Waveform::Dc(volts),
    };
    // The input side.
    place(&mut s, source(5.0), -18, 0, Rotation::R0); // (-18,-2) (-18,2)
    let switch = K::Switch {
        closed: true,
        r_on: SWITCH_R_ON,
        r_off: SWITCH_R_OFF,
        momentary: false,
    };
    place(&mut s, switch, -13, -5, Rotation::R0); // (-15,-5) (-11,-5)
    place(&mut s, r(330.0), -8, -5, Rotation::R0); // (-10,-5) (-6,-5)
    wire(&mut s, &[(-18, -2), (-18, -5), (-15, -5)]);
    wire(&mut s, &[(-11, -5), (-10, -5)]);
    wire(&mut s, &[(-6, -5), (-3, -5), (-3, -2)]);
    wire(&mut s, &[(-3, 2), (-3, 5), (-18, 5), (-18, 2)]);
    place(&mut s, K::Ground, -18, 5, Rotation::R0);
    s.add_label("IN", Point::new(-3, -4));
    // The output side: its LED's anode is towards the supply.
    place(&mut s, source(12.0), 20, 0, Rotation::R0); // (20,-2) (20,2)
    place(&mut s, r(1e3), 14, -8, Rotation::R0); // (12,-8) (16,-8)
    let red = K::Led {
        color: LedColor::Red,
    };
    place(&mut s, red, 8, -8, Rotation::R180); // A (10,-8) K (6,-8)
    wire(&mut s, &[(20, -2), (20, -8), (16, -8)]);
    wire(&mut s, &[(12, -8), (10, -8)]);
    wire(&mut s, &[(6, -8), (3, -8), (3, -2)]);
    wire(&mut s, &[(3, 2), (3, 5), (20, 5), (20, 2)]);
    place(&mut s, r(1e6), 20, 7, Rotation::R90); // (20,5) (20,9)
    place(&mut s, K::Ground, 20, 9, Rotation::R0);
    s.add_label("VOUT", Point::new(3, -4));
    s
}

/// 1N4148 into a smoothing capacitor and 1 kΩ load, from 10 V 50 Hz.
pub(crate) fn half_wave_rectifier() -> Schematic {
    ladder(
        sine(10.0, 50.0),
        (
            K::Diode {
                model: "1N4148".into(),
            },
            Rotation::R0,
        ),
        vec![c(100e-6), r(1e3)],
        Rotation::R90,
    )
}

/// 12 V through 470 Ω to a 1N750 (4.7 V) zener and a 1 kΩ load.
pub(crate) fn zener_regulator() -> Schematic {
    let mut s = ladder(
        K::VoltageSource {
            waveform: Waveform::Dc(12.0),
        },
        (r(470.0), Rotation::R0),
        vec![
            K::Diode {
                model: "1N750".into(),
            },
            r(1e3),
        ],
        // Cathode up: the zener is reverse-biased.
        Rotation::R270,
    );
    // The load resistor reads better upright too.
    if let Some(load) = s.components.iter_mut().find(|c| c.designator == "R2") {
        load.rotation = Rotation::R90;
    }
    s
}

/// Mains (325 V peak, 50 Hz: 230 V) stepped down 20:1, rectified by a bridge
/// of four diodes and smoothed by 470 µF into 1 kΩ: about 14.5 V with a
/// little ripple. Scope VOUT, and AC1 and AC2, the two ends of the secondary.
pub(crate) fn transformer_supply() -> Schematic {
    let mut s = Schematic::new();
    rectified_mains(&mut s, 22, 22);
    place(&mut s, r(1e3), 22, 0, Rotation::R90); // (22,-2) (22,2)
    across_the_rails(&mut s, 22);
    s.add_label("VOUT", Point::new(19, -8));
    s
}

/// Mains stepped down 20:1 and rectified by a bridge rectifier part, which
/// does the work of the four diodes of [`transformer_supply`]: about 14 V
/// with a little ripple across 470 µF and 1 kΩ. Scope VOUT, and AC1 and AC2.
pub(crate) fn bridge_supply() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, sine(325.0, 50.0), -18, 0, Rotation::R0); // (-18,-2) (-18,2)
    let mut transformer = K::transformer(false);
    if let K::Transformer {
        ratio,
        primary_resistance,
        secondary_resistance,
        ..
    } = &mut transformer
    {
        (*ratio, *primary_resistance, *secondary_resistance) = (20.0, 40.0, 0.2);
    }
    // P1 (-8,-2) P2 (-8,2) S1 (-2,-2) S2 (-2,2).
    place(&mut s, transformer, -5, 0, Rotation::R0);
    place(&mut s, K::Ground, -13, 2, Rotation::R0);
    wire(&mut s, &[(-18, -2), (-8, -2)]);
    wire(&mut s, &[(-18, 2), (-8, 2)]);
    // AC1 (5,0), AC2 (11,0), + (8,-3), - (8,3). The second end of the
    // secondary comes round by its name, not by a wire across the outputs.
    place(&mut s, K::BridgeRectifier, 8, 0, Rotation::R0);
    wire(&mut s, &[(-2, -2), (2, -2), (2, 0), (5, 0)]);
    named_wire(&mut s, (-2, 2), (1, 2), (0, 2), "AC2");
    named_wire(&mut s, (11, 0), (14, 0), (13, 0), "AC2");
    wire(&mut s, &[(8, -3), (8, -8), (22, -8)]);
    wire(&mut s, &[(8, 3), (8, 8), (22, 8)]);
    place(&mut s, K::Ground, 13, 8, Rotation::R0);
    place(&mut s, c(470e-6), 16, 0, Rotation::R90); // (16,-2) (16,2)
    place(&mut s, r(1e3), 22, 0, Rotation::R90); // (22,-2) (22,2)
    for x in [16, 22] {
        across_the_rails(&mut s, x);
    }
    s.add_label("VIN", Point::new(-14, -2));
    s.add_label("AC1", Point::new(0, -2));
    s.add_label("VOUT", Point::new(19, -8));
    s
}

/// 12 V through 1 kΩ to a TL431 with a divider of two 10 kΩ resistors from
/// its K to REF to A: it takes what current it must to hold K at 2.495 V
/// times (1 + 10 / 10), 5 V, whatever the supply or the 2.2 kΩ load do. Try
/// DC transfer on the supply, or change a divider resistor.
pub(crate) fn tl431_regulator() -> Schematic {
    let mut s = Schematic::new();
    let supply = K::VoltageSource {
        waveform: Waveform::Dc(12.0),
    };
    place(&mut s, supply, 0, 0, Rotation::R0); // + (0,-2) - (0,2)
    wire(&mut s, &[(0, -2), (0, -8), (4, -8)]);
    place(&mut s, r(1e3), 6, -8, Rotation::R0); // (4,-8) (8,-8)
    wire(&mut s, &[(8, -8), (26, -8)]);
    wire(&mut s, &[(0, 2), (0, 8), (26, 8)]);
    place(&mut s, K::Ground, 4, 8, Rotation::R0);
    // The load.
    place(&mut s, r(2.2e3), 14, 0, Rotation::R90); // (14,-2) (14,2)
    across_the_rails(&mut s, 14);
    // The divider, and the TL431: REF (24,0), K (26,-2), A (26,2).
    place(&mut s, r(10e3), 20, -4, Rotation::R90); // (20,-6) (20,-2)
    place(&mut s, r(10e3), 20, 4, Rotation::R90); // (20,2) (20,6)
    wire(&mut s, &[(20, -8), (20, -6)]);
    wire(&mut s, &[(20, -2), (20, 2)]);
    wire(&mut s, &[(20, 6), (20, 8)]);
    place(&mut s, K::Tl431, 26, 0, Rotation::R0);
    wire(&mut s, &[(20, 0), (24, 0)]);
    wire(&mut s, &[(26, -2), (26, -8)]);
    wire(&mut s, &[(26, 2), (26, 8)]);
    s.add_label("VIN", Point::new(2, -8));
    s.add_label("VOUT", Point::new(17, -8));
    s.add_label("REF", Point::new(22, 0));
    s
}

/// A 5 V logic switch turns a 12 Ω load on and off through a TIP120: 4 mA
/// into its base is enough for about 0.9 A, with about 0.7 V left across the
/// transistor. Double-click the switch.
pub(crate) fn tip120_switch() -> Schematic {
    tip120_switch_with(true)
}

fn tip120_switch_with(on: bool) -> Schematic {
    let mut s = Schematic::new();
    let supply = K::VoltageSource {
        waveform: Waveform::Dc(12.0),
    };
    place(&mut s, supply, 18, 0, Rotation::R0); // + (18,-2) - (18,2)
    wire(&mut s, &[(18, -2), (18, -8), (10, -8)]);
    wire(&mut s, &[(18, 2), (18, 8), (10, 8)]);
    place(&mut s, K::Ground, 14, 8, Rotation::R0);
    // The load, and the transistor under it: C (10,0), B (6,2), E (10,4).
    place(&mut s, r(12.0), 10, -4, Rotation::R90); // (10,-6) (10,-2)
    wire(&mut s, &[(10, -8), (10, -6)]);
    wire(&mut s, &[(10, -2), (10, 0)]);
    let tip120 = K::Bjt {
        polarity: Polarity::N,
        model: "TIP120".into(),
    };
    place(&mut s, tip120, 8, 2, Rotation::R0);
    wire(&mut s, &[(10, 4), (10, 8)]);
    // The logic switch, and 1 kΩ to the base.
    place(&mut s, K::LogicSwitch { high: on }, -4, 2, Rotation::R0); // Y (-1,2)
    wire(&mut s, &[(-1, 2), (0, 2)]);
    place(&mut s, r(1e3), 2, 2, Rotation::R0); // (0,2) (4,2)
    named_wire(&mut s, (4, 2), (6, 2), (5, 2), "BASE");
    s.add_label("LOAD", Point::new(10, -1));
    s
}

/// A 100 Hz logic clock at 30% duty switches a 12 V DC motor (12 Ω, 5 mH, held
/// still) through a TIP120, so it gets about a third of the supply. When the
/// transistor turns off the winding keeps its current going through the
/// flyback diode, so MOTOR stays within a diode drop of 12 V; without it the
/// collector would be driven far above the supply. Scope MOTOR.
pub(crate) fn tip120_motor_driver() -> Schematic {
    tip120_motor_driver_with(true)
}

fn tip120_motor_driver_with(flyback: bool) -> Schematic {
    let mut s = Schematic::new();
    let supply = K::VoltageSource {
        waveform: Waveform::Dc(12.0),
    };
    place(&mut s, supply, 18, 0, Rotation::R0); // + (18,-2) - (18,2)
    wire(&mut s, &[(18, -2), (18, -8), (10, -8)]);
    wire(&mut s, &[(18, 2), (18, 8), (10, 8)]);
    place(&mut s, K::Ground, 14, 8, Rotation::R0);
    // The motor, and the transistor under it: C (10,0), B (6,2), E (10,4).
    let motor = K::DcMotor {
        resistance: 12.0,
        inductance: 5e-3,
    };
    place(&mut s, motor, 10, -4, Rotation::R90); // (10,-6) (10,-2)
    wire(&mut s, &[(10, -8), (10, -6)]);
    wire(&mut s, &[(10, -2), (10, 0)]);
    let tip120 = K::Bjt {
        polarity: Polarity::N,
        model: "TIP120".into(),
    };
    place(&mut s, tip120, 8, 2, Rotation::R0);
    wire(&mut s, &[(10, 4), (10, 8)]);
    if flyback {
        let diode = K::Diode {
            model: "1N4007".into(),
        };
        place(&mut s, diode, 14, -4, Rotation::R270); // K (14,-6) A (14,-2)
        wire(&mut s, &[(14, -6), (14, -8)]);
        wire(&mut s, &[(14, -2), (14, 0), (10, 0)]);
    }
    let clock = K::Clock {
        frequency: 100.0,
        duty: 0.3,
    };
    place(&mut s, clock, -4, 2, Rotation::R0); // Y (-1,2)
    wire(&mut s, &[(-1, 2), (0, 2)]);
    place(&mut s, r(1e3), 2, 2, Rotation::R0); // (0,2) (4,2)
    wire(&mut s, &[(4, 2), (6, 2)]);
    s.add_label("MOTOR", Point::new(10, -1));
    s
}

/// The rectifier of [`transformer_supply`] feeding a 7805, with the
/// capacitors its data sheet asks for, and 50 Ω drawing 100 mA from it: a
/// steady 5 V from about 14 V with 2 V of ripple. Scope VDC and VOUT.
pub(crate) fn regulated_supply() -> Schematic {
    let mut s = Schematic::new();
    // IN (27,-8), GND (32,-4), OUT (37,-8).
    rectified_mains(&mut s, 27, 48);
    place(&mut s, c(330e-9), 22, 0, Rotation::R90); // (22,-2) (22,2)
    place(&mut s, K::Lm7805, 32, -8, Rotation::R0);
    wire(&mut s, &[(32, -4), (32, 8)]);
    wire(&mut s, &[(37, -8), (48, -8)]);
    place(&mut s, c(100e-9), 42, 0, Rotation::R90); // (42,-2) (42,2)
    place(&mut s, r(50.0), 48, 0, Rotation::R90); // (48,-2) (48,2)
    for x in [22, 42, 48] {
        across_the_rails(&mut s, x);
    }
    s.add_label("VDC", Point::new(19, -8));
    s.add_label("VOUT", Point::new(45, -8));
    s
}

/// +15 V and -15 V from one transformer: its centre tap is ground, a bridge
/// gives about 20 V each side of it, smoothed by 1000 µF, and a 7815 and a
/// 7915 steady them, each into 150 Ω (100 mA). 10 kΩ empties each smoothing
/// capacitor once the power is off. Scope VDC, VNDC, VOUT and VNEG.
pub(crate) fn split_supply() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, sine(325.0, 50.0), -18, 0, Rotation::R0); // (-18,-2) (-18,2)
    let mut transformer = K::transformer(true);
    if let K::Transformer {
        ratio,
        primary_resistance,
        secondary_resistance,
        ..
    } = &mut transformer
    {
        // 15 V each side of the tap.
        (*ratio, *primary_resistance, *secondary_resistance) = (7.5, 40.0, 0.5);
    }
    // P1 (-8,-2) P2 (-8,2) S1 (-2,-2) CT (-2,0) S2 (-2,2).
    place(&mut s, transformer, -5, 0, Rotation::R0);
    place(&mut s, K::Ground, -13, 2, Rotation::R0);
    wire(&mut s, &[(-18, -2), (-8, -2)]);
    wire(&mut s, &[(-18, 2), (-8, 2)]);
    for x in [4, 10] {
        for y in [-5, 5] {
            let diode = K::Diode {
                model: GENERIC_DIODE.into(),
            };
            place(&mut s, diode, x, y, Rotation::R270); // K (x,y-2) A (x,y+2)
        }
        wire(&mut s, &[(x, -3), (x, 3)]);
        wire(&mut s, &[(x, -7), (x, -8)]);
        wire(&mut s, &[(x, 7), (x, 8)]);
    }
    wire(&mut s, &[(-2, -2), (4, -2)]);
    wire(&mut s, &[(-2, 2), (10, 2)]);
    // The rails: positive above, ground from the tap, negative below.
    wire(&mut s, &[(4, -8), (33, -8)]);
    wire(&mut s, &[(4, 8), (33, 8)]);
    wire(&mut s, &[(-2, 0), (54, 0)]);
    place(&mut s, K::Ground, 13, 1, Rotation::R0);
    wire(&mut s, &[(13, 0), (13, 1)]);
    // IN (33,-8), GND (38,-4), OUT (43,-8).
    let positive = K::Regulator {
        part: RegulatorPart::Lm7815,
    };
    place(&mut s, positive, 38, -8, Rotation::R0);
    wire(&mut s, &[(38, -4), (38, 0)]);
    wire(&mut s, &[(43, -8), (54, -8)]);
    // GND (38,12), IN (33,8), OUT (43,8).
    let negative = K::Regulator {
        part: RegulatorPart::Lm7915,
    };
    place(&mut s, negative, 38, 8, Rotation::R0);
    place(&mut s, K::Ground, 38, 13, Rotation::R0);
    wire(&mut s, &[(38, 12), (38, 13)]);
    wire(&mut s, &[(43, 8), (54, 8)]);
    // Each side the same, upside down: an electrolytic's + is towards the
    // top of both.
    let electrolytic = |capacitance, rating| K::Electrolytic {
        capacitance,
        rating,
        initial_voltage: None,
    };
    for (x, kind) in [
        (16, electrolytic(1000e-6, 35.0)),
        (22, r(10e3)),
        (28, c(330e-9)),
        (48, electrolytic(100e-6, 25.0)),
        (54, r(150.0)),
    ] {
        for (y, rail) in [(-4, -8), (4, 8)] {
            place(&mut s, kind.clone(), x, y, Rotation::R90);
            let (near, far) = if y < 0 {
                (y - 2, y + 2)
            } else {
                (y + 2, y - 2)
            };
            wire(&mut s, &[(x, rail), (x, near)]);
            wire(&mut s, &[(x, far), (x, 0)]);
        }
    }
    s.add_label("VIN", Point::new(-14, -2));
    s.add_label("VDC", Point::new(19, -8));
    s.add_label("VNDC", Point::new(19, 8));
    s.add_label("VOUT", Point::new(51, -8));
    s.add_label("VNEG", Point::new(51, 8));
    s
}

/// The job of [`transformer_supply`] done with two diodes: the centre tap is
/// ground, and the two ends of the secondary take turns to feed the output.
/// Only one diode is in the way, so it gives a little more than a bridge, from
/// a secondary of twice the turns. Scope AC1, AC2 and VOUT.
pub(crate) fn centre_tapped_supply() -> Schematic {
    let mut s = Schematic::new();
    place(&mut s, sine(325.0, 50.0), -18, 0, Rotation::R0); // (-18,-2) (-18,2)
    let mut transformer = K::transformer(true);
    if let K::Transformer {
        ratio,
        primary_resistance,
        secondary_resistance,
        ..
    } = &mut transformer
    {
        // 11.5 V each side of the tap.
        (*ratio, *primary_resistance, *secondary_resistance) = (10.0, 40.0, 0.4);
    }
    // P1 (-8,-2) P2 (-8,2) S1 (-2,-2) CT (-2,0) S2 (-2,2).
    place(&mut s, transformer, -5, 0, Rotation::R0);
    place(&mut s, K::Ground, -13, 2, Rotation::R0);
    wire(&mut s, &[(-18, -2), (-8, -2)]);
    wire(&mut s, &[(-18, 2), (-8, 2)]);
    for y in [-8, 4] {
        let diode = K::Diode {
            model: GENERIC_DIODE.into(),
        };
        place(&mut s, diode, 6, y, Rotation::R0); // A (4,y) K (8,y)
    }
    wire(&mut s, &[(-2, -2), (-2, -8), (4, -8)]);
    wire(&mut s, &[(-2, 2), (-2, 4), (4, 4)]);
    wire(&mut s, &[(8, 4), (10, 4), (10, -8)]);
    wire(&mut s, &[(8, -8), (22, -8)]);
    wire(&mut s, &[(-2, 0), (2, 0), (2, 8), (22, 8)]);
    place(&mut s, c(470e-6), 16, 0, Rotation::R90); // (16,-2) (16,2)
    place(&mut s, r(1e3), 22, 0, Rotation::R90); // (22,-2) (22,2)
    for x in [16, 22] {
        across_the_rails(&mut s, x);
    }
    place(&mut s, K::Ground, 13, 8, Rotation::R0);
    s.add_label("VIN", Point::new(-14, -2));
    s.add_label("AC1", Point::new(0, -8));
    s.add_label("AC2", Point::new(-1, 4));
    s.add_label("VOUT", Point::new(19, -8));
    s
}

/// Join the upright part at `x` to the rails above and below it.
fn across_the_rails(s: &mut Schematic, x: i32) {
    wire(s, &[(x, -8), (x, -2)]);
    wire(s, &[(x, 2), (x, 8)]);
}

/// Mains stepped down and rectified by a bridge, smoothed by 470 µF at
/// x = 16, onto a positive rail at y = -8 that reaches `top` and a ground
/// rail at y = 8 that reaches `bottom`.
fn rectified_mains(s: &mut Schematic, top: i32, bottom: i32) {
    place(s, sine(325.0, 50.0), -18, 0, Rotation::R0); // (-18,-2) (-18,2)
    let mut transformer = K::transformer(false);
    if let K::Transformer {
        ratio,
        primary_resistance,
        secondary_resistance,
        ..
    } = &mut transformer
    {
        (*ratio, *primary_resistance, *secondary_resistance) = (20.0, 40.0, 0.2);
    }
    // P1 (-8,-2) P2 (-8,2) S1 (-2,-2) S2 (-2,2).
    place(s, transformer, -5, 0, Rotation::R0);
    place(s, K::Ground, -13, 2, Rotation::R0);
    wire(s, &[(-18, -2), (-8, -2)]);
    wire(s, &[(-18, 2), (-8, 2)]);
    // The bridge: two columns of diodes, all pointing up, between the output
    // (y = -8) and ground (y = 8), with a secondary end to each middle.
    for x in [4, 10] {
        for y in [-5, 5] {
            let diode = K::Diode {
                model: GENERIC_DIODE.into(),
            };
            place(s, diode, x, y, Rotation::R270); // K (x,y-2) A (x,y+2)
        }
        wire(s, &[(x, -3), (x, 3)]);
        wire(s, &[(x, -7), (x, -8)]);
        wire(s, &[(x, 7), (x, 8)]);
    }
    wire(s, &[(-2, -2), (4, -2)]);
    wire(s, &[(-2, 2), (10, 2)]);
    wire(s, &[(4, -8), (top, -8)]);
    wire(s, &[(4, 8), (bottom, 8)]);
    place(s, c(470e-6), 16, 0, Rotation::R90); // (16,-2) (16,2)
    across_the_rails(s, 16);
    place(s, K::Ground, 13, 8, Rotation::R0);
    s.add_label("VIN", Point::new(-14, -2));
    s.add_label("AC1", Point::new(0, -2));
    s.add_label("AC2", Point::new(0, 2));
}

/// A complementary MOSFET pair. Use Instruments → DC transfer on VIN.
pub(crate) fn cmos_inverter() -> Schematic {
    let mut s = Schematic::new();
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Dc(5.0),
        },
        -8,
        0,
        Rotation::R0,
    ); // (-8,-2) (-8,2)
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Dc(2.5),
        },
        -4,
        1,
        Rotation::R0,
    ); // (-4,-1) (-4,3)
    // P-channel flipped vertically so its source is at the top:
    // S (10,-6), D (10,-2), G (6,-4).
    let mp = place(
        &mut s,
        K::Mosfet {
            polarity: Polarity::P,
            model: GENERIC_PMOS.into(),
        },
        8,
        -4,
        Rotation::R180,
    );
    s.component_mut(mp).expect("just added").mirrored = true;
    // N-channel: D (10,0), S (10,4), G (6,2).
    place(
        &mut s,
        K::Mosfet {
            polarity: Polarity::N,
            model: GENERIC_NMOS.into(),
        },
        8,
        2,
        Rotation::R0,
    );
    place(&mut s, K::Ground, 2, 6, Rotation::R0);
    wire(&mut s, &[(-8, -2), (-8, -8), (10, -8), (10, -6)]);
    wire(&mut s, &[(10, -2), (10, 0)]);
    wire(&mut s, &[(10, -1), (13, -1)]);
    wire(&mut s, &[(6, -4), (6, 2)]);
    wire(&mut s, &[(-4, -1), (6, -1)]);
    wire(&mut s, &[(10, 4), (10, 6)]);
    wire(&mut s, &[(-8, 2), (-8, 6), (10, 6)]);
    wire(&mut s, &[(-4, 3), (-4, 6)]);
    s.add_label("VIN", Point::new(-2, -1));
    s.add_label("VOUT", Point::new(13, -1));
    s
}

pub(crate) fn place(s: &mut Schematic, kind: K, x: i32, y: i32, rotation: Rotation) -> ComponentId {
    ensure_model(s, &kind);
    let id = s.add_component(kind, Point::new(x, y));
    s.component_mut(id).expect("just added").rotation = rotation;
    id
}

/// Add a wire through a sequence of points.
pub(crate) fn wire(s: &mut Schematic, points: &[(i32, i32)]) {
    for w in points.windows(2) {
        s.add_wire(Point::new(w[0].0, w[0].1), Point::new(w[1].0, w[1].1));
    }
}

pub(crate) fn r(ohms: f64) -> K {
    K::Resistor { resistance: ohms }
}

fn c(farads: f64) -> K {
    K::Capacitor {
        capacitance: farads,
        initial_voltage: None,
    }
}

/// 10 V across two 1 kΩ resistors; VOUT = 5 V.
pub(crate) fn voltage_divider() -> Schematic {
    let mut s = Schematic::new();
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Dc(10.0),
        },
        0,
        0,
        Rotation::R0,
    ); // + (0,-2) - (0,2)
    place(&mut s, r(1e3), 4, -2, Rotation::R0); // (2,-2) (6,-2)
    place(&mut s, r(1e3), 8, 0, Rotation::R90); // (8,-2) (8,2)
    place(&mut s, K::Ground, 4, 2, Rotation::R0);
    wire(&mut s, &[(0, -2), (2, -2)]);
    wire(&mut s, &[(6, -2), (8, -2)]);
    wire(&mut s, &[(0, 2), (8, 2)]);
    s.add_label("VOUT", Point::new(7, -2));
    s
}

/// A voltage-divider-biased NPN stage with a bypassed emitter resistor and a
/// 10 mV, 1 kHz input.
pub(crate) fn common_emitter_amplifier() -> Schematic {
    let mut s = Schematic::new();
    let npn = K::Bjt {
        polarity: Polarity::N,
        model: "2N3904".into(),
    };
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Dc(12.0),
        },
        -10,
        0,
        Rotation::R0,
    ); // (-10,-2) (-10,2)
    place(&mut s, r(47e3), 0, -8, Rotation::R90); // (0,-10) (0,-6)
    place(&mut s, r(10e3), 0, 4, Rotation::R90); // (0,2) (0,6)
    place(&mut s, r(4.7e3), 8, -8, Rotation::R90); // (8,-10) (8,-6)
    place(&mut s, r(1e3), 8, 6, Rotation::R90); // (8,4) (8,8)
    place(&mut s, npn, 6, 0, Rotation::R0); // C (8,-2) B (4,0) E (8,2)
    place(&mut s, c(100e-6), 11, 6, Rotation::R90); // (11,4) (11,8)
    place(&mut s, c(10e-6), -3, 0, Rotation::R0); // (-5,0) (-1,0)
    place(
        &mut s,
        K::VoltageSource {
            waveform: Waveform::Sine {
                offset: 0.0,
                amplitude: 1e-3,
                frequency: 1e3,
                delay: 0.0,
                damping: 0.0,
                phase: 0.0,
            },
        },
        -7,
        3,
        Rotation::R0,
    ); // (-7,1) (-7,5)
    place(&mut s, K::Ground, -4, 10, Rotation::R0);

    // Supply rails.
    wire(&mut s, &[(-10, -2), (-10, -10), (8, -10)]);
    wire(&mut s, &[(-10, 2), (-10, 10), (11, 10)]);
    // Bias divider and base.
    wire(&mut s, &[(0, -6), (0, 2)]);
    wire(&mut s, &[(0, 0), (4, 0)]);
    wire(&mut s, &[(0, 6), (0, 10)]);
    // Collector and emitter.
    wire(&mut s, &[(8, -6), (8, -2)]);
    wire(&mut s, &[(8, 2), (8, 4)]);
    wire(&mut s, &[(8, 3), (11, 3), (11, 4)]);
    wire(&mut s, &[(8, 8), (8, 10)]);
    wire(&mut s, &[(11, 8), (11, 10)]);
    // Input.
    wire(&mut s, &[(-1, 0), (0, 0)]);
    wire(&mut s, &[(-5, 0), (-7, 0), (-7, 1)]);
    wire(&mut s, &[(-7, 5), (-7, 10)]);

    s.add_label("VOUT", Point::new(8, -4));
    s.add_label("VIN", Point::new(-6, 0));
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::build_netlist;
    use dunbrec_sim::{Circuit, operating_point};

    #[test]
    fn examples_are_clean_and_simulate() {
        for ex in examples() {
            let s = (ex.build)();
            // As anything loaded from a file must be.
            assert!(s.check().is_ok(), "{}", ex.name);
            let netlist = build_netlist(&s);
            assert!(
                netlist.diagnostics.is_empty(),
                "{}: {:?}",
                ex.name,
                netlist.diagnostics
            );
            let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
            let op = operating_point(&circuit).unwrap();
            let high = |n: &str| op.voltage_by_name(n).unwrap() > 2.5;
            if ex.name.starts_with("Arduino") {
                // Pins float until the firmware runs; see `arduino_examples_run`.
                continue;
            }
            match ex.name {
                // A = 1, B = 0.
                "Logic gates" => {
                    assert!(!high("AND") && high("OR") && high("XOR"));
                    continue;
                }
                // Astable: no steady state to check; see `timer555_examples_run`.
                "555 LED blinker" => continue,
                "555 one-shot" => {
                    assert!(!high("OUT"), "waits for a trigger");
                    continue;
                }
                // Stations are silent at the operating point.
                "Crystal radio" => {
                    assert!(op.voltage_by_name("AUDIO").unwrap().abs() < 1e-3);
                    continue;
                }
                // At rest the green LED is fed and the red one is not.
                "Relay driver" => {
                    let at = |net: &str| op.voltage_by_name(net).unwrap();
                    assert!(at("NC") > 11.9, "{}", at("NC"));
                    // Only the open contact's leakage: too little to light it.
                    assert!(at("NO") < 2.0, "{}", at("NO"));
                    assert!((at("COIL") - 5.0).abs() < 0.1, "{}", at("COIL"));
                    continue;
                }
                // Gate low at the operating point: nothing gets through.
                "CD4066 gated tone" => {
                    assert!(op.voltage_by_name("OUT").unwrap().abs() < 0.05);
                    continue;
                }
                // Waiting for START: the SCR blocks and the LED is dark.
                "Latching SCR alarm" => {
                    assert!(op.voltage_by_name("ANODE").unwrap() > 10.0);
                    continue;
                }
                // The supply starts at zero, so the triac is off.
                "Triac lamp dimmer" => continue,
                // Loaded from the switches: D7 is high.
                "74HC165 parallel to serial" => {
                    assert!(high("Q7") && !high("NQ7"));
                    continue;
                }
                // Count 0: a to f.
                "CD4511 digit counter" => {
                    assert!("abcdef".chars().all(|c| high(&c.to_string())) && !high("g"));
                    continue;
                }
                // Address 0 is the one that is low.
                "74HC138 chaser" => {
                    assert!(!high("Y0") && (1..8).all(|k| high(&format!("Y{k}"))));
                    continue;
                }
                // Astable: see `the_schmitt_oscillator_blinks`.
                "74HC14 Schmitt oscillator" => continue,
                // The first switch is low.
                "74HC151 serialiser" => {
                    assert!(!high("Y") && high("NY"));
                    continue;
                }
                // The counter is at 0, and SEL picks it.
                "74HC157 source selector" => {
                    assert!((0..4).all(|k| !high(&format!("Y{k}"))));
                    continue;
                }
                // The switch is on: the load pulls the collector down.
                "TIP120 load switch" => {
                    let load = op.voltage_by_name("LOAD").unwrap();
                    assert!((0.4..1.2).contains(&load), "{load}");
                    continue;
                }
                // The clock starts low: the transistor is off.
                "TIP120 motor driver" => {
                    let motor = op.voltage_by_name("MOTOR").unwrap();
                    assert!(motor > 11.9, "{motor}");
                    continue;
                }
                "Binary counter" => {
                    assert!(
                        ["Q0", "Q1", "Q2", "Q3"].iter().all(|q| !high(q)),
                        "starts at 0"
                    );
                    continue;
                }
                _ => {}
            }
            let vout = op.voltage_by_name("VOUT").unwrap();
            match ex.name {
                "Voltage divider" => assert!((vout - 5.0).abs() < 1e-9),
                "Common-emitter amplifier" => assert!(vout > 3.0 && vout < 10.0, "VOUT = {vout}"),
                // Sine sources are 0 V at the operating point.
                "RC low-pass filter"
                | "Half-wave rectifier"
                | "Transformer power supply"
                | "Centre-tapped power supply"
                | "Bridge rectifier supply"
                | "Split ±15 V power supply" => {
                    assert!(vout.abs() < 1e-6, "{vout}")
                }
                "Regulated power supply" => assert!(vout.abs() < 0.05, "{vout}"),
                // The microphone is powered, and both amplifiers rest at half
                // the supply.
                "Microphone preamplifier" => {
                    let at = |net: &str| op.voltage_by_name(net).unwrap();
                    assert!((4.0..6.0).contains(&at("MIC")), "{}", at("MIC"));
                    assert!((at("PRE") - 6.0).abs() < 0.1, "{}", at("PRE"));
                    assert!((vout - 6.0).abs() < 0.2, "{vout}");
                    assert!(at("SPK").abs() < 1e-3);
                }
                "TL431 shunt regulator" => assert!((4.9..5.1).contains(&vout), "VOUT = {vout}"),
                "Zener regulator" => assert!(vout > 4.4 && vout < 4.9, "VOUT = {vout}"),
                "CMOS inverter" => assert!(vout > 0.0 && vout < 5.0, "VOUT = {vout}"),
                // Sine input at 0 V: only the input offset shows.
                "Op-amp inverting amplifier" => assert!(vout.abs() < 0.05, "VOUT = {vout}"),
                // The LM386's output rests at half the supply, and nothing
                // steady reaches the speaker.
                "LM386 speaker amplifier" => {
                    assert!((vout - 4.5).abs() < 0.2, "VOUT = {vout}");
                    assert!(op.voltage_by_name("SPK").unwrap().abs() < 1e-3);
                }
                // Switch closed: the transistor is fully on.
                "Opto-coupler" => assert!(vout > 0.0 && vout < 0.5, "VOUT = {vout}"),
                // The square wave starts low, at -1 V.
                "Square wave harmonics" => assert!((vout + 1.0).abs() < 0.01, "VOUT = {vout}"),
                other => panic!("no expectation for {other}"),
            }
        }
    }

    /// Run `schematic` for `seconds` and give the least and most of each of
    /// the `nets` from `after` on.
    fn swings<const N: usize>(
        schematic: &Schematic,
        seconds: f64,
        after: f64,
        nets: [&str; N],
    ) -> [(f64, f64); N] {
        use dunbrec_sim::{TransientOptions, transient};
        let netlist = build_netlist(schematic);
        let circuit = Circuit::from_netlist(&netlist, &schematic.models).unwrap();
        let options = TransientOptions::new(seconds).with_max_step(50e-6);
        let result = transient(circuit, options).unwrap();
        let from = result.times.iter().position(|&t| t > after).unwrap();
        nets.map(|net| {
            result.voltage(net).unwrap()[from..]
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, b), &v| (a.min(v), b.max(v)))
        })
    }

    #[test]
    fn the_triac_dimmer_fires_part_way_into_each_half_cycle() {
        let s = triac_dimmer();
        let [(low, high)] = swings(&s, 0.06, 0.02, ["LAMP"]);
        // The triac holds off the supply until it fires: some way up, but
        // never to the crest (17 V), and the same on the way down.
        assert!((5.0..16.0).contains(&high), "{high}");
        assert!((-16.0..-5.0).contains(&low), "{low}");
    }

    #[test]
    fn the_scr_example_stays_on_after_start_is_let_go_until_reset() {
        use dunbrec_sim::{Transient, TransientOptions};
        let s = scr_latch();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        let mut sim = Transient::new(circuit, TransientOptions::free_running(10e-6)).unwrap();
        // RESET is placed before START.
        let switches: Vec<usize> = (0..netlist.elements.len())
            .filter(|&i| matches!(netlist.elements[i].kind, K::Switch { .. }))
            .collect();
        let (reset, start) = (switches[0], switches[1]);
        let anode = netlist.node_by_name("ANODE").unwrap().0;
        let press = |sim: &mut Transient, which: usize, closed: bool, until: f64| {
            let mut element = netlist.elements[which].clone();
            if let K::Switch { closed: c, .. } = &mut element.kind {
                *c = closed;
            }
            assert!(sim.update_element(which, &element, &s.models).unwrap());
            while sim.time() < until {
                sim.step().unwrap();
            }
            sim.sample().voltages[anode]
        };
        assert!(press(&mut sim, start, false, 1e-3) > 10.0, "waiting");
        assert!(press(&mut sim, start, true, 2e-3) < 2.0, "started");
        assert!(press(&mut sim, start, false, 3e-3) < 2.0, "latched");
        assert!(press(&mut sim, reset, true, 4e-3) < 0.1, "shorted");
        assert!(press(&mut sim, reset, false, 5e-3) > 10.0, "reset");
    }

    #[test]
    fn the_relay_example_changes_over_and_its_diode_takes_the_spike() {
        use dunbrec_sim::{Transient, TransientOptions};
        let s = relay_driver();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        let mut sim = Transient::new(circuit, TransientOptions::free_running(100e-6)).unwrap();
        let switch = netlist
            .elements
            .iter()
            .position(|e| matches!(e.kind, K::Switch { .. }))
            .unwrap();
        let node = |name: &str| netlist.node_by_name(name).unwrap().0;
        let mut highest: f64 = 0.0;
        // Closed for 30 ms, then open again.
        for (closed, until) in [(true, 30e-3), (false, 60e-3)] {
            let mut element = netlist.elements[switch].clone();
            if let K::Switch { closed: c, .. } = &mut element.kind {
                *c = closed;
            }
            assert!(sim.update_element(switch, &element, &s.models).unwrap());
            while sim.time() < until {
                let sample = sim.step().unwrap().unwrap().sample;
                highest = highest.max(sample.voltages[node("COIL")]);
            }
            let sample = sim.sample();
            assert_eq!(sample.relays[0].1, closed);
            assert_eq!(sample.voltages[node("NO")] > 11.9, closed);
            assert_eq!(sample.voltages[node("NC")] > 11.9, !closed);
        }
        assert!((5.4..6.2).contains(&highest), "{highest}");
    }

    #[test]
    fn the_crystal_radio_tunes_each_of_its_stations() {
        use crate::earphones::EarMeter;
        use dunbrec_sim::{Transient, TransientOptions};
        let radio = crystal_radio();
        // Where the knob is, and the tone heard there.
        for (turned, tone) in [(0.30, 500.0), (0.07, 800.0), (0.70, 300.0)] {
            let mut s = radio.clone();
            for part in &mut s.components {
                if let K::VariableCapacitor { setting, .. } = &mut part.kind {
                    *setting = turned;
                }
            }
            let netlist = build_netlist(&s);
            let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
            let options = TransientOptions::free_running(4e-6);
            let mut sim = Transient::new(circuit, options).unwrap();
            let mut meter = EarMeter::new(&netlist);
            while sim.time() < 13e-3 {
                let sample = sim.step().unwrap().unwrap().sample;
                meter.add(&sample);
            }
            let heard = meter.heard().into_values().next().unwrap();
            let pitch = heard.frequency.unwrap();
            assert!((pitch / tone - 1.0).abs() < 0.08, "{turned}: {heard:?}");
            assert!(heard.level > 0.08, "{turned}: {heard:?}");
        }
    }

    #[test]
    fn the_microphone_is_heard_at_the_speaker() {
        let nets = ["MIC", "PRE", "SPK"];
        let [mic, pre, speaker] = swings(&microphone_preamplifier(), 60e-3, 50e-3, nets);
        let peak = |(low, high): (f64, f64)| (high - low) / 2.0;
        assert!((peak(mic) - 0.022).abs() < 0.002, "{mic:?}");
        assert!((peak(pre) - 0.236).abs() < 0.025, "{pre:?}");
        assert!((1.7..2.7).contains(&peak(speaker)), "{speaker:?}");
        assert!((speaker.0 + speaker.1).abs() < 0.3, "{speaker:?}");
    }

    #[test]
    fn the_regulated_supply_holds_5_volts_through_the_ripple() {
        let nets = ["VDC", "VOUT"];
        let [raw, out] = swings(&regulated_supply(), 0.12, 0.08, nets);
        assert!(raw.0 > 8.0 && raw.1 - raw.0 > 1.0, "{raw:?}");
        assert!(
            (out.0 - 5.0).abs() < 0.05 && (out.1 - 5.0).abs() < 0.05,
            "{out:?}"
        );
    }

    #[test]
    fn the_split_supply_holds_both_15_volt_rails() {
        let nets = ["VDC", "VNDC", "VOUT", "VNEG"];
        let [high, low, plus, minus] = swings(&split_supply(), 0.2, 0.14, nets);
        println!("{high:?} {low:?} {plus:?} {minus:?}");
        // Enough over the outputs even in the dips of the ripple.
        assert!(high.0 > 17.5 && high.1 < 25.0, "{high:?}");
        assert!(low.1 < -17.5 && low.0 > -25.0, "{low:?}");
        for (rail, wanted) in [(plus, 15.0), (minus, -15.0)] {
            assert!(
                (rail.0 - wanted).abs() < 0.1 && (rail.1 - wanted).abs() < 0.1,
                "{rail:?}"
            );
        }
    }

    /// Run `schematic` for `seconds` and say which of `nets` are high at each
    /// of the times in `at`.
    fn levels_at<const N: usize>(
        schematic: &Schematic,
        seconds: f64,
        at: &[f64],
        nets: [&str; N],
    ) -> Vec<[bool; N]> {
        use dunbrec_sim::{TransientOptions, transient};
        let netlist = build_netlist(schematic);
        let circuit = Circuit::from_netlist(&netlist, &schematic.models).unwrap();
        let result = transient(circuit, TransientOptions::new(seconds)).unwrap();
        at.iter()
            .map(|&t| {
                let i = result.times.partition_point(|&x| x <= t) - 1;
                nets.map(|net| result.voltage(net).unwrap()[i] > 2.5)
            })
            .collect()
    }

    /// A time in the middle of each of the first `n` counts of a 1 kHz clock
    /// that starts low: the counter is at k from (k - 0.5) ms to (k + 0.5) ms.
    fn counts(n: usize) -> Vec<f64> {
        (0..n).map(|k| k as f64 * 1e-3 + 0.1e-3).collect()
    }

    #[test]
    fn the_74hc165_example_sends_its_switches_out_last_bit_first() {
        let mut s = parallel_to_serial_with(false, 1000.0);
        // Let /PL go high after a millisecond, in place of the switch (they
        // are both one pin): the clock's first edge, at 0.5 ms, loads nothing.
        let pl = s
            .components
            .iter_mut()
            .find(|c| matches!(c.kind, K::LogicSwitch { .. }))
            .unwrap();
        pl.kind = K::Clock {
            frequency: 100.0,
            duty: 0.9,
        };
        let mut times = vec![0.9e-3];
        times.extend((1..=8).map(|n| f64::from(n) * 1e-3 + 0.5e-3 + 0.25e-3));
        let seen = levels_at(&s, 10e-3, &times, ["Q7", "NQ7"]);
        // Loaded, then D6 down to D0, then the zeros it shifts in.
        let bit = |k: i32| k >= 0 && PARALLEL_WORD >> k & 1 == 1;
        for (n, [q7, nq7]) in seen.into_iter().enumerate() {
            let wanted = bit(7 - n as i32);
            assert_eq!((q7, nq7), (wanted, !wanted), "after {n} shifts");
        }
    }

    #[test]
    fn the_cd4511_example_counts_on_its_digit() {
        let segments = [
            "abcdef", "bc", "abdeg", "abcdg", "bcfg", "acdfg", "cdefg", "abc", "abcdefg", "abcfg",
        ];
        let nets = ["a", "b", "c", "d", "e", "f", "g"];
        let seen = levels_at(&decoder_display_with(1000.0), 17e-3, &counts(16), nets);
        for (count, lit) in seen.into_iter().enumerate() {
            let wanted = segments.get(count).copied().unwrap_or("");
            let wanted: Vec<bool> = "abcdefg".chars().map(|c| wanted.contains(c)).collect();
            assert_eq!(lit.to_vec(), wanted, "count {count}");
        }
    }

    #[test]
    fn the_74hc138_example_walks_its_dark_led_and_then_lights_them_all() {
        let nets = ["Y0", "Y1", "Y2", "Y3", "Y4", "Y5", "Y6", "Y7"];
        let seen = levels_at(&decoder_chaser_with(1000.0), 17e-3, &counts(16), nets);
        for (count, outputs) in seen.into_iter().enumerate() {
            let wanted: Vec<bool> = (0..8).map(|k| k != count).collect();
            assert_eq!(outputs.to_vec(), wanted, "count {count}");
        }
    }

    #[test]
    fn the_74hc151_example_sends_its_switches_one_after_another() {
        let seen = levels_at(
            &multiplexer_serialiser_with(1000.0),
            17e-3,
            &counts(16),
            ["Y", "NY"],
        );
        for (count, [y, ny]) in seen.into_iter().enumerate() {
            // Eight bits, then the chip is off for eight counts.
            let wanted = count < 8 && MULTIPLEXER_WORD >> count & 1 == 1;
            assert_eq!((y, ny), (wanted, !wanted), "count {count}");
        }
    }

    #[test]
    fn the_74hc157_example_shows_the_counter_or_the_switches() {
        let nets = ["Y0", "Y1", "Y2", "Y3"];
        let counting = levels_at(
            &source_selector_with(false, 1000.0),
            17e-3,
            &counts(16),
            nets,
        );
        for (count, outputs) in counting.into_iter().enumerate() {
            let wanted: Vec<bool> = (0..4).map(|k| count >> k & 1 == 1).collect();
            assert_eq!(outputs.to_vec(), wanted, "count {count}");
        }
        // With SEL high the same count shows nothing of the counter.
        let switches = levels_at(&source_selector_with(true, 1000.0), 5e-3, &counts(4), nets);
        for outputs in switches {
            assert_eq!(outputs, SELECTOR_WORD);
        }
    }

    #[test]
    fn the_schmitt_oscillator_blinks_at_the_rate_its_parts_give() {
        use dunbrec_sim::{TransientOptions, transient};
        let s = schmitt_oscillator();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        let result = transient(circuit, TransientOptions::new(5.0)).unwrap();
        let edges = rising(&result.times, result.voltage("OUT").unwrap(), 2.5);
        assert!(edges.len() >= 4, "{edges:?}");
        // RC (1 s) times ln(3.6 / 2.8) + ln(2.2 / 1.4), from the chip's
        // switching points.
        for pair in edges.windows(2) {
            let period = pair[1] - pair[0];
            assert!((0.65..0.75).contains(&period), "{period}");
        }
    }

    #[test]
    fn the_bridge_supply_gives_a_smooth_dc_output() {
        let [out] = swings(&bridge_supply(), 0.12, 0.08, ["VOUT"]);
        assert!(out.0 > 12.5 && out.1 < 16.0, "{out:?}");
        assert!(out.1 - out.0 < 1.5, "ripple {out:?}");
    }

    #[test]
    fn the_tip120_example_switches_its_load() {
        let load = |on| {
            let s = tip120_switch_with(on);
            let netlist = build_netlist(&s);
            let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
            let op = operating_point(&circuit).unwrap();
            (
                op.voltage_by_name("LOAD").unwrap(),
                op.voltage_by_name("BASE").unwrap(),
            )
        };
        let (on, base) = load(true);
        assert!((0.4..1.2).contains(&on), "{on}");
        assert!((1.5..3.0).contains(&base), "{base}");
        let (off, _) = load(false);
        assert!(off > 11.9, "{off}");
    }

    #[test]
    fn the_tip120_motor_driver_is_protected_by_its_diode() {
        use dunbrec_sim::{TransientOptions, transient};
        let peak = |flyback| {
            let s = tip120_motor_driver_with(flyback);
            let netlist = build_netlist(&s);
            assert!(netlist.diagnostics.is_empty(), "{:?}", netlist.diagnostics);
            let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
            let res = transient(circuit, TransientOptions::new(0.1).with_max_step(2e-5)).unwrap();
            let v = res.voltage("MOTOR").unwrap();
            // After the first few cycles: highest, and lowest while on.
            let late: Vec<f64> = res
                .times
                .iter()
                .zip(v)
                .filter(|&(&t, _)| t > 0.05)
                .map(|(_, &v)| v)
                .collect();
            (
                late.iter().copied().fold(f64::MIN, f64::max),
                late.iter().copied().fold(f64::MAX, f64::min),
            )
        };
        let (high, low) = peak(true);
        assert!((12.0..13.5).contains(&high), "{high}");
        assert!(low < 3.0, "{low}");
        // Without the diode the collector flies far above the supply.
        let (bare, _) = peak(false);
        assert!(bare > 20.0, "{bare}");
    }

    /// Times at which `v` crosses `level` upwards.
    fn rising(times: &[f64], v: &[f64], level: f64) -> Vec<f64> {
        (1..v.len())
            .filter(|&i| v[i - 1] < level && v[i] >= level)
            .map(|i| times[i])
            .collect()
    }

    #[test]
    fn timer555_examples_run() {
        use dunbrec_sim::{TransientOptions, transient};
        let s = timer555_blinker();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        let res = transient(circuit, TransientOptions::new(3.5).with_max_step(2e-3)).unwrap();
        let out = res.voltage("OUT").unwrap();
        let rises = rising(&res.times, out, 4.5);
        assert!(rises.len() >= 3, "{rises:?}");
        // Steady cycles (after the first, which starts from 0 V).
        let period = rises[2] - rises[1];
        let expected = std::f64::consts::LN_2 * (1e3 + 2.0 * 68e3) * 10e-6;
        assert!((period / expected - 1.0).abs() < 0.02, "period {period}");

        // The op-amp example amplifies by -10: 5 V peak out. With 1 MHz
        // gain-bandwidth the closed-loop bandwidth is ~90 kHz, so at 1 kHz
        // the output lags by ~0.6°, up to ~60 mV from an exact -10 x VIN.
        let s = opamp_inverting();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        let res = transient(circuit, TransientOptions::new(3e-3).with_max_step(10e-6)).unwrap();
        let (vin, vout) = (res.voltage("VIN").unwrap(), res.voltage("VOUT").unwrap());
        let peak = vout.iter().cloned().fold(f64::MIN, f64::max);
        assert!((peak - 5.0).abs() < 0.05, "peak {peak}");
        for (i, t) in res.times.iter().enumerate() {
            if *t > 1e-3 {
                assert!((vout[i] + 10.0 * vin[i]).abs() < 0.1, "t = {t}");
            }
        }
    }

    #[test]
    fn gated_tone_passes_the_tone_only_while_the_gate_is_high() {
        use dunbrec_sim::{TransientOptions, transient};
        let s = gated_tone();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        let res = transient(circuit, TransientOptions::new(30e-3).with_max_step(20e-6)).unwrap();
        let (out, gate) = (res.voltage("OUT").unwrap(), res.voltage("GATE").unwrap());
        // Gate high 0–5 ms of every 10 ms (after the 1 µs edge): the output
        // swings with the tone (about 4.5 ± 2 V, a little less across the
        // 180 Ω); low 5–10 ms: it sits at 0 V.
        for k in 0..3 {
            let t0 = f64::from(k) * 10e-3;
            let window = |from: f64, to: f64| {
                let v: Vec<f64> = res
                    .times
                    .iter()
                    .zip(out)
                    .filter(|(t, _)| **t >= t0 + from && **t <= t0 + to)
                    .map(|(_, v)| *v)
                    .collect();
                (
                    v.iter().cloned().fold(f64::MAX, f64::min),
                    v.iter().cloned().fold(f64::MIN, f64::max),
                )
            };
            let (lo, hi) = window(1e-3, 4.9e-3);
            assert!(hi > 6.0 && lo < 3.0, "burst {k}: {lo} .. {hi} V");
            let (lo, hi) = window(5.5e-3, 9.9e-3);
            assert!(lo > -0.05 && hi < 0.05, "silence {k}: {lo} .. {hi} V");
        }
        assert!(gate.iter().any(|&g| g > 8.9));
    }

    #[test]
    fn the_transformer_supply_gives_a_smooth_dc_output() {
        use dunbrec_sim::{TransientOptions, transient};
        let s = transformer_supply();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
        let res = transient(circuit, TransientOptions::new(0.2).with_max_step(200e-6)).unwrap();
        let settled: Vec<f64> = res
            .times
            .iter()
            .zip(res.voltage("VOUT").unwrap())
            .filter(|(t, _)| **t > 0.1)
            .map(|(_, v)| *v)
            .collect();
        let low = settled.iter().cloned().fold(f64::MAX, f64::min);
        let high = settled.iter().cloned().fold(f64::MIN, f64::max);
        println!("{low} .. {high} V in {} steps", res.times.len());
        assert!(low > 13.5 && high < 15.5, "{low} .. {high}");
        assert!(
            high - low > 0.1 && high - low < 0.5,
            "ripple {}",
            high - low
        );
        // Ringing between the leakage inductance and the diodes must not
        // slow it to a crawl.
        assert!(res.times.len() < 5000, "{} steps", res.times.len());
    }

    #[test]
    fn the_centre_tapped_supply_is_fed_by_each_end_in_turn() {
        let s = centre_tapped_supply();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        assert!(circuit.warnings().is_empty(), "{:?}", circuit.warnings());
        let nets = ["AC1", "AC2", "VOUT"];
        let [one, two, out] = swings(&s, 0.2, 0.1, nets);
        // The two ends swing alike, either side of the grounded tap.
        for (low, high) in [one, two] {
            assert!(high > 15.0 && high < 17.0 && low < -15.0, "{low} .. {high}");
        }
        assert!(out.0 > 14.5 && out.1 < 16.0, "{out:?}");
        // Topped up every half cycle: little ripple.
        assert!(out.1 - out.0 > 0.1 && out.1 - out.0 < 0.5, "{out:?}");
    }

    #[test]
    fn examples_to_watch_or_work_run_in_real_time_on_auto() {
        for (name, by_eye) in [
            ("555 LED blinker", true),
            ("555 one-shot", true),
            ("Binary counter", true),
            ("Logic gates", true),
            ("TIP120 load switch", true),
            ("74HC165 parallel to serial", true),
            ("CD4511 digit counter", true),
            ("74HC14 Schmitt oscillator", true),
            ("Relay driver", true),
            ("Arduino blink", true),
            ("Common-emitter amplifier", false),
            ("Transformer power supply", false),
        ] {
            let ex = examples().iter().find(|e| e.name == name).unwrap();
            let netlist = build_netlist(&(ex.build)());
            assert_eq!(crate::app::worked_by_eye(&netlist), by_eye, "{name}");
        }
    }

    #[test]
    fn the_square_wave_has_the_harmonics_the_analyser_should_find() {
        use dunbrec_instruments::Spectrum;
        use dunbrec_sim::{TransientOptions, transient};
        let netlist = build_netlist(&square_wave_harmonics());
        let circuit = Circuit::from_netlist(&netlist, &Default::default()).unwrap();
        let mut analyser = Spectrum::default();
        let options =
            TransientOptions::new(analyser.record() * 1.5).with_max_step(analyser.sample_step());
        let res = transient(circuit, options).unwrap();
        let peaks = |analyser: &mut Spectrum, name| {
            analyser.clear();
            for (&t, &v) in res.times.iter().zip(res.voltage(name).unwrap()) {
                analyser.push(t, v);
            }
            analyser.update();
            analyser.reading().unwrap().peaks.clone()
        };
        let input = peaks(&mut analyser, "VIN");
        // Half way between harmonics the screen is clear.
        let reading = analyser.reading().unwrap();
        for hz in [200.0, 600.0, 1800.0, 2000.0, 9800.0] {
            let level = reading.lines[(hz / reading.spacing).round() as usize];
            assert!(level < 2e-3, "{hz} Hz: {level}");
        }
        let output = peaks(&mut analyser, "VOUT");
        for (found, harmonic) in input.iter().zip([1.0, 3.0, 5.0]) {
            assert!((found.frequency - harmonic * 1e3).abs() < 5.0, "{input:?}");
            assert!(
                (found.amplitude * harmonic - 1.273).abs() < 0.03,
                "{input:?}"
            );
        }
        // The filter, 3 dB down at 1.6 kHz: |H| = 1 / sqrt(1 + (f/fc)^2).
        for (i, harmonic) in [1.0_f64, 3.0, 5.0].into_iter().enumerate() {
            let gain = output[i].amplitude / input[i].amplitude;
            let ideal = 1.0 / (1.0 + (harmonic * 1e3 / 1591.5).powi(2)).sqrt();
            assert!((gain - ideal).abs() < 0.02, "{harmonic}: {gain} {ideal}");
        }
    }

    #[test]
    fn the_opto_coupler_switches() {
        let led_current = |closed: bool| {
            let mut s = opto_coupler();
            for c in &mut s.components {
                if let K::Switch { closed: c, .. } = &mut c.kind {
                    *c = closed;
                }
            }
            let netlist = build_netlist(&s);
            let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
            let op = operating_point(&circuit).unwrap();
            // The only LED part: the one the output lights.
            op.current("LED1").unwrap()
        };
        assert!(led_current(false).abs() < 1e-6, "{}", led_current(false));
        let on = led_current(true);
        assert!((8e-3..11e-3).contains(&on), "{on}");
    }

    #[test]
    fn the_counter_example_shows_its_count() {
        use dunbrec_sim::{TransientOptions, transient};
        let s = arduino_counter();
        let netlist = build_netlist(&s);
        let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
        // Into the second count: it shows 1, with the leading digits blank.
        let started = std::time::Instant::now();
        let res = transient(circuit, TransientOptions::new(0.15).with_max_step(1e-3)).unwrap();
        println!(
            "0.15 s in {:?}, {} steps",
            started.elapsed(),
            res.times.len()
        );
        let driver = netlist
            .elements
            .iter()
            .find(|e| matches!(e.kind, K::Max7219 { .. }))
            .unwrap();
        let volts = |pin: &str| {
            let at = driver.kind.pins().iter().position(|p| p.name == pin);
            let node = driver.nodes[at.unwrap()];
            res.voltage(&netlist.nodes[node.0].name).unwrap()
        };
        let segments = ["A", "B", "C", "D", "E", "F", "G"];
        let shown = |digit: &str| -> String {
            let low = volts(digit);
            // The last time its turn is well under way.
            let i = (1..res.times.len())
                .rev()
                .find(|&i| low[i] < 1.0 && res.times[i] - res.times[i - 1] > 1e-6)
                .expect("its turn comes");
            segments
                .iter()
                .filter(|s| volts(s)[i] > 1.5)
                .copied()
                .collect()
        };
        assert_eq!(shown("DIG0"), "BC");
        for digit in ["DIG1", "DIG2", "DIG3"] {
            assert_eq!(shown(digit), "", "{digit}");
        }
    }

    #[test]
    fn arduino_examples_run() {
        use dunbrec_sim::{TransientOptions, transient};
        let run = |s: &Schematic, t: f64| {
            let netlist = build_netlist(s);
            let circuit = Circuit::from_netlist(&netlist, &s.models).unwrap();
            transient(circuit, TransientOptions::new(t).with_max_step(1e-3)).unwrap()
        };
        let res = run(&arduino_blink(), 0.6);
        assert!(*res.voltage("D13").unwrap().last().unwrap() > 4.5);
        let small = atmega168_blink();
        assert!(small.components.iter().any(|c| matches!(
            c.kind,
            K::Mcu {
                chip: dunbrec_core::Chip::Atmega168,
                ..
            }
        )));
        let res = run(&small, 0.6);
        assert!(*res.voltage("D13").unwrap().last().unwrap() > 4.5);
        let res = run(&arduino_fade(), 0.6);
        let v = *res.voltage("VOUT").unwrap().last().unwrap();
        assert!(v > 0.5 && v < 4.5, "VOUT = {v}");
        let res = run(&arduino_pot_serial(), 0.6);
        let v = *res.voltage("VOUT").unwrap().last().unwrap();
        assert!((v - 2.5).abs() < 0.1, "VOUT = {v}");
        let text: String = res.serial.iter().map(|b| b.byte as char).collect();
        // 2.5 V sits on the 511/512 code boundary.
        assert!(text.contains("A0 = 051"), "{text:?}");
    }
}
