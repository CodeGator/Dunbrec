//! What connectors are called, and what can be plugged into each.

use dunbrec_core::units::format_value;
use dunbrec_core::{ConnectorForm, Plug};

/// A supply of `volts` with `ohms` inside, made for `rating` amps.
const fn supply(volts: f64, ohms: f64, rating: f64) -> Plug {
    Plug::Supply {
        volts,
        ohms,
        rating,
    }
}

// The resistances and currents are round figures of Dunbrec's own.
pub(crate) const NINE_VOLT: Plug = supply(9.0, 2.0, 0.5);
pub(crate) const ADAPTER_9V: Plug = supply(9.0, 0.3, 1.0);
pub(crate) const CHARGER: Plug = supply(5.0, 0.2, 1.5);

/// The ready-made things to plug into a connector, besides nothing.
pub(crate) fn choices(form: ConnectorForm) -> Vec<(&'static str, Plug)> {
    match form {
        ConnectorForm::Battery => vec![
            ("9 V battery", NINE_VOLT),
            ("1 AA cell (1.5 V)", supply(1.5, 0.15, 1.0)),
            ("2 AA cells (3 V)", supply(3.0, 0.3, 1.0)),
            ("3 AA cells (4.5 V)", supply(4.5, 0.45, 1.0)),
            ("4 AA cells (6 V)", supply(6.0, 0.6, 1.0)),
        ],
        ConnectorForm::BarrelJack => vec![
            ("5 V, 2 A adapter", supply(5.0, 0.2, 2.0)),
            ("9 V, 1 A adapter", ADAPTER_9V),
            ("12 V, 1 A adapter", supply(12.0, 0.3, 1.0)),
        ],
        ConnectorForm::UsbPower => vec![
            ("Computer port (0.5 A)", supply(5.0, 0.3, 0.5)),
            ("Charger (1.5 A)", CHARGER),
            ("Charger (3 A)", supply(5.0, 0.15, 3.0)),
        ],
        ConnectorForm::Terminal2 => vec![
            ("Supply", supply(12.0, 0.1, 5.0)),
            ("Load", Plug::Load { ohms: 100.0 }),
        ],
        ConnectorForm::Terminal3 => vec![(
            "Split supply (+ common −)",
            Plug::Split {
                volts: 15.0,
                ohms: 0.1,
                rating: 1.0,
            },
        )],
        ConnectorForm::Header { .. } => vec![],
    }
}

pub(crate) fn name(form: ConnectorForm) -> &'static str {
    match form {
        ConnectorForm::Battery => "Battery",
        ConnectorForm::BarrelJack => "DC barrel jack",
        ConnectorForm::UsbPower => "USB power socket",
        ConnectorForm::Terminal2 | ConnectorForm::Terminal3 => "Screw terminal",
        ConnectorForm::Header { .. } => "Pin header",
    }
}

/// How many ways it has, where that tells one from another.
pub(crate) fn size(form: ConnectorForm) -> String {
    match form {
        ConnectorForm::Terminal2 => "2-way".into(),
        ConnectorForm::Terminal3 => "3-way".into(),
        ConnectorForm::Header { pins } => format!("{pins} pins"),
        _ => String::new(),
    }
}

/// What is written on the schematic.
pub(crate) fn summary(form: ConnectorForm, plug: Plug) -> String {
    let volts = |v| format_value(v, "V");
    match plug {
        Plug::Nothing => match form {
            ConnectorForm::Header { .. } => size(form),
            _ => "nothing plugged in".into(),
        },
        Plug::Supply { volts: v, .. } => volts(v),
        Plug::Load { ohms } => format!("{} load", format_value(ohms, "Ω")),
        Plug::Split { volts: v, .. } => format!("±{}", volts(v)),
    }
}

pub(crate) fn search_words(form: ConnectorForm) -> &'static str {
    match form {
        ConnectorForm::Battery => "connector cell aa 9v power supply",
        ConnectorForm::BarrelJack => "connector power adapter wall wart supply socket",
        ConnectorForm::UsbPower => "connector power supply charger vbus",
        ConnectorForm::Terminal2 | ConnectorForm::Terminal3 => "connector block",
        ConnectorForm::Header { .. } => "connector socket strip",
    }
}
