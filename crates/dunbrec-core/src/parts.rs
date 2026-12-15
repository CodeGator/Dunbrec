//! Device models of real, widely used parts.
//!
//! These are the published manufacturer SPICE parameter sets (Fairchild /
//! ON Semiconductor for the transistors; the industry-standard models for
//! the diodes, as distributed with common SPICE tools), except the germanium
//! 1N34A and those marked as our own fits. Dunbrec's simulator tests check each against
//! the part's datasheet limits.
//!
//! Parameters Dunbrec does not model yet (temperature coefficients such as
//! XTI/XTB/EG, ITF/VTF/XTF, soft-breakdown terms) are kept so the models
//! export unchanged, and are ignored by the simulator.

use crate::models::{DeviceModel, ModelKind};

/// A library part: its model and a one-line description.
pub struct LibraryPart {
    pub model: DeviceModel,
    pub description: &'static str,
}

fn m(name: &str, kind: ModelKind, params: &[(&str, f64)]) -> DeviceModel {
    params
        .iter()
        .fold(DeviceModel::new(name, kind), |m, (k, v)| m.with(k, *v))
}

pub fn standard_parts() -> Vec<LibraryPart> {
    vec![
        LibraryPart {
            description: "General-purpose small-signal NPN transistor (40 V, 200 mA)",
            model: m(
                "2N3904",
                ModelKind::Npn,
                &[
                    ("IS", 6.734e-15),
                    ("XTI", 3.0),
                    ("EG", 1.11),
                    ("VAF", 74.03),
                    ("BF", 416.4),
                    ("NE", 1.259),
                    ("ISE", 6.734e-15),
                    ("IKF", 66.78e-3),
                    ("XTB", 1.5),
                    ("BR", 0.7371),
                    ("NC", 2.0),
                    ("ISC", 0.0),
                    ("IKR", 0.0),
                    ("RC", 1.0),
                    ("CJC", 3.638e-12),
                    ("MJC", 0.3085),
                    ("VJC", 0.75),
                    ("FC", 0.5),
                    ("CJE", 4.493e-12),
                    ("MJE", 0.2593),
                    ("VJE", 0.75),
                    ("TR", 239.5e-9),
                    ("TF", 301.2e-12),
                    ("ITF", 0.4),
                    ("VTF", 4.0),
                    ("XTF", 2.0),
                    ("RB", 10.0),
                ],
            ),
        },
        LibraryPart {
            description: "General-purpose small-signal PNP transistor (40 V, 200 mA)",
            model: m(
                "2N3906",
                ModelKind::Pnp,
                &[
                    ("IS", 1.41e-15),
                    ("XTI", 3.0),
                    ("EG", 1.11),
                    ("VAF", 18.7),
                    ("BF", 180.7),
                    ("NE", 1.5),
                    ("ISE", 0.0),
                    ("IKF", 80e-3),
                    ("XTB", 1.5),
                    ("BR", 4.977),
                    ("NC", 2.0),
                    ("ISC", 0.0),
                    ("IKR", 0.0),
                    ("RC", 2.5),
                    ("CJC", 9.728e-12),
                    ("MJC", 0.5776),
                    ("VJC", 0.75),
                    ("FC", 0.5),
                    ("CJE", 8.063e-12),
                    ("MJE", 0.3677),
                    ("VJE", 0.75),
                    ("TR", 33.42e-9),
                    ("TF", 179.3e-12),
                    ("ITF", 0.4),
                    ("VTF", 4.0),
                    ("XTF", 6.0),
                    ("RB", 10.0),
                ],
            ),
        },
        LibraryPart {
            description: "Small-signal switching diode (100 V, 200 mA)",
            model: m(
                "1N4148",
                ModelKind::Diode,
                &[
                    ("IS", 2.52e-9),
                    ("RS", 0.568),
                    ("N", 1.752),
                    ("CJO", 4e-12),
                    ("M", 0.4),
                    ("TT", 20e-9),
                ],
            ),
        },
        LibraryPart {
            description: "Small-signal switching diode (100 V, 200 mA); the same die and SPICE model as the 1N4148",
            model: m(
                "1N914",
                ModelKind::Diode,
                &[
                    ("IS", 2.52e-9),
                    ("RS", 0.568),
                    ("N", 1.752),
                    ("CJO", 4e-12),
                    ("M", 0.4),
                    ("TT", 20e-9),
                ],
            ),
        },
        LibraryPart {
            description: "Germanium point-contact diode, the usual radio detector",
            // Our own figures, fitted to the data sheet's limits (at least
            // 5 mA at 1 V, little leakage at -10 V) and a germanium diode's
            // low forward voltage. No breakdown voltage: it would be drawn as
            // a zener.
            model: m(
                "1N34A",
                ModelKind::Diode,
                &[
                    ("IS", 2e-7),
                    ("N", 1.3),
                    ("RS", 50.0),
                    ("CJO", 0.8e-12),
                    ("M", 0.3),
                    ("VJ", 0.45),
                    ("EG", 0.67),
                ],
            ),
        },
        LibraryPart {
            description: "4.7 V zener diode (500 mW)",
            model: m(
                "1N750",
                ModelKind::Diode,
                &[
                    ("IS", 880.5e-18),
                    ("RS", 0.25),
                    ("N", 1.0),
                    ("CJO", 175e-12),
                    ("M", 0.5516),
                    ("VJ", 0.75),
                    ("FC", 0.5),
                    ("ISR", 1.859e-9),
                    ("NR", 2.0),
                    ("BV", 4.7),
                    ("IBV", 20.245e-3),
                    ("NBV", 1.6989),
                    ("IBVL", 1.9556e-3),
                    ("NBVL", 14.976),
                ],
            ),
        },
        // The rest are our own fits to typical data sheet figures.
        LibraryPart {
            description: "Rectifier diode (50 V, 1 A)",
            model: rectifier("1N4001", 50.0),
        },
        LibraryPart {
            description: "Rectifier diode (1000 V, 1 A)",
            model: rectifier("1N4007", 1000.0),
        },
        LibraryPart {
            description: "Schottky rectifier diode (40 V, 1 A)",
            // About 0.35 V at 0.1 A and 0.55 V at 1 A.
            model: m(
                "1N5819",
                ModelKind::Diode,
                &[
                    ("IS", 3e-6),
                    ("N", 1.05),
                    ("RS", 0.19),
                    ("CJO", 180e-12),
                    ("M", 0.45),
                    ("VJ", 0.4),
                    ("EG", 0.69),
                    ("BV", 40.0),
                    ("IBV", 1e-3),
                ],
            ),
        },
        LibraryPart {
            description: "Small-signal NPN transistor (45 V, 100 mA), gain group B",
            model: m(
                "BC547B",
                ModelKind::Npn,
                &[
                    ("IS", 2.4e-14),
                    ("BF", 330.0),
                    ("VAF", 80.0),
                    ("IKF", 0.1),
                    ("ISE", 3e-15),
                    ("NE", 1.5),
                    ("BR", 6.0),
                    ("RB", 10.0),
                    ("RC", 1.0),
                    ("CJC", 4e-12),
                    ("CJE", 11e-12),
                    ("TF", 4.5e-10),
                    ("TR", 1e-7),
                ],
            ),
        },
        LibraryPart {
            description: "Small-signal PNP transistor (45 V, 100 mA), gain group B",
            model: m(
                "BC557B",
                ModelKind::Pnp,
                &[
                    ("IS", 3.8e-14),
                    ("BF", 330.0),
                    ("VAF", 40.0),
                    ("IKF", 0.08),
                    ("ISE", 1e-14),
                    ("NE", 1.5),
                    ("BR", 10.0),
                    ("RB", 10.0),
                    ("RC", 1.5),
                    ("CJC", 9e-12),
                    ("CJE", 12e-12),
                    ("TF", 6e-10),
                    ("TR", 1e-7),
                ],
            ),
        },
        LibraryPart {
            description: "NPN power Darlington transistor (60 V, 5 A)",
            // Two junctions to turn on: about 1.7 V with 0.1 mA into the base
            // and 2.4 V at 3 A with 12 mA, and a gain of 1000 or more. About
            // 1.5 V is left across it at 3 A. It has no diode across it, as
            // the real one does.
            model: m(
                "TIP120",
                ModelKind::Npn,
                &[
                    ("IS", 4e-16),
                    ("NF", 2.0),
                    ("BF", 1500.0),
                    ("VAF", 100.0),
                    ("IKF", 6.0),
                    ("RB", 40.0),
                    ("RC", 0.3),
                    ("BR", 0.2),
                    ("NR", 2.0),
                    ("CJC", 100e-12),
                    ("CJE", 300e-12),
                    ("TF", 1e-7),
                ],
            ),
        },
        LibraryPart {
            description: "Small N-channel MOSFET (60 V, 200 mA)",
            // Turns on near 2.1 V; about 1.8 ohms with 10 V on the gate.
            model: m(
                "2N7000",
                ModelKind::Nmos,
                &[
                    ("VTO", 2.1),
                    ("KP", 0.17),
                    ("RD", 0.6),
                    ("RS", 0.4),
                    ("LAMBDA", 0.01),
                    ("CGSO", 20e-12),
                    ("CGDO", 5e-12),
                    ("CBD", 25e-12),
                ],
            ),
        },
        LibraryPart {
            description: "Small-signal N-channel JFET for amplifiers (25 V, 3 mA)",
            // Our own fit to typical data sheet values: pinches off near
            // -2 V, with about 3 mA at zero gate voltage.
            model: m(
                "2N5457",
                ModelKind::Njf,
                &[
                    ("VTO", -2.0),
                    ("BETA", 0.75e-3),
                    ("LAMBDA", 0.01),
                    ("CGS", 4.5e-12),
                    ("CGD", 3e-12),
                    ("PB", 1.0),
                ],
            ),
        },
        LibraryPart {
            description: "Small-signal P-channel JFET for amplifiers (40 V, 3 mA)",
            // Our own fit to typical data sheet values: pinches off near
            // +2 V, with about 3 mA at zero gate voltage (VTO is negative, as
            // SPICE has it for a P-channel part too).
            model: m(
                "2N5460",
                ModelKind::Pjf,
                &[
                    ("VTO", -2.0),
                    ("BETA", 0.75e-3),
                    ("LAMBDA", 0.01),
                    ("CGS", 5e-12),
                    ("CGD", 4e-12),
                    ("PB", 1.0),
                ],
            ),
        },
        LibraryPart {
            description: "N-channel JFET switch (35 V, about 30 mA)",
            // Our own fit to typical data sheet values: pinches off near
            // -3 V, with about 25 mA at zero gate voltage.
            model: m(
                "J111",
                ModelKind::Njf,
                &[
                    ("VTO", -3.0),
                    ("BETA", 2.8e-3),
                    ("LAMBDA", 0.01),
                    ("RD", 10.0),
                    ("RS", 10.0),
                    ("CGS", 5e-12),
                    ("CGD", 5e-12),
                    ("PB", 1.0),
                ],
            ),
        },
        LibraryPart {
            description: "N-channel power MOSFET (100 V, 33 A)",
            // Turns on near 3.5 V; about 44 milliohms with 10 V on the gate.
            model: m(
                "IRF540N",
                ModelKind::Nmos,
                &[
                    ("VTO", 3.5),
                    ("KP", 20.0),
                    ("RD", 0.025),
                    ("RS", 0.012),
                    ("LAMBDA", 0.005),
                    ("CGSO", 1.8e-9),
                    ("CGDO", 130e-12),
                    ("CBD", 700e-12),
                ],
            ),
        },
    ]
}

/// A 1 A rectifier of the 1N4000 series, which differ in the voltage they
/// stand: about 0.93 V at 1 A.
pub(crate) fn rectifier(name: &str, volts: f64) -> DeviceModel {
    m(
        name,
        ModelKind::Diode,
        &[
            ("IS", 7e-9),
            ("N", 1.8),
            ("RS", 0.04),
            ("CJO", 15e-12),
            ("M", 0.38),
            ("TT", 5e-6),
            ("BV", volts),
            ("IBV", 5e-6),
        ],
    )
}

/// The library model called `name` (case-insensitive), if there is one.
pub fn standard_model(name: &str) -> Option<DeviceModel> {
    standard_parts()
        .into_iter()
        .map(|p| p.model)
        .find(|m| m.name.eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup() {
        assert_eq!(standard_model("2n3904").unwrap().kind, ModelKind::Npn);
        assert_eq!(standard_model("1N750").unwrap().get_or("BV", 0.0), 4.7);
        assert_eq!(standard_model("1n914").unwrap().kind, ModelKind::Diode);
        assert!(standard_model("BC999").is_none());
    }
}
