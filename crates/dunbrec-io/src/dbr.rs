//! The native `.dbr` file format: a versioned RON document wrapping a
//! [`Schematic`].
//!
//! ```ron
//! (
//!     format: "dunbrec",
//!     version: 1,
//!     schematic: ( components: [...], wires: [...], ... ),
//! )
//! ```
//!
//! Version 2 added buses, electrolytic capacitors, connectors and more
//! regulators; a circuit without any of them is still written as 1.
//!
//! Older versions are upgraded on load by [`migrate`]; files from a newer
//! Dunbrec are rejected rather than silently misread.

use std::borrow::Cow;
use std::path::Path;

use dunbrec_core::files::{MOST_CIRCUIT, read_text};
use dunbrec_core::{Component, ComponentKind, SOURCE_PREFIX, Schematic, source_language_of};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const FORMAT_TAG: &str = "dunbrec";
pub const CURRENT_VERSION: u32 = 2;

#[derive(Debug, Error)]
pub enum DbrError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("not a Dunbrec file (format tag '{0}')")]
    WrongFormat(String),
    #[error("file version {found} is newer than this Dunbrec supports (up to {supported})")]
    UnsupportedVersion { found: u32, supported: u32 },
    #[error("malformed file: {0}")]
    Parse(#[source] ron::error::SpannedError),
    /// An older version number that there never was.
    #[error("malformed file: unknown file version {0}")]
    UnknownVersion(u32),
    #[error("the file cannot be used: {0}")]
    Invalid(&'static str),
    #[error("could not serialise schematic: {0}")]
    Serialise(#[source] ron::Error),
}

#[derive(Serialize)]
struct DbrOut<'a> {
    format: &'a str,
    version: u32,
    schematic: &'a Schematic,
}

/// Read only the header first, so a future version with an incompatible body
/// gives a clear version error rather than a parse error.
#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

#[derive(Deserialize)]
struct DbrIn {
    schematic: Schematic,
}

/// Whether an older Dunbrec would misread the circuit. It would drop a bus
/// and join its taps' names right across the circuit, and could not read the
/// newer parts at all: better that it says the file is newer.
fn needs_version_2(schematic: &Schematic) -> bool {
    !schematic.buses.is_empty()
        || !schematic.groups.is_empty()
        || schematic.components.iter().any(|c| {
            matches!(
                c.kind,
                ComponentKind::Regulator { .. }
                    | ComponentKind::Electrolytic { .. }
                    | ComponentKind::Connector { .. }
                    | ComponentKind::Hc595
                    | ComponentKind::LogicIc { .. }
                    | ComponentKind::Max7219 { .. }
                    | ComponentKind::Uln2003
                    | ComponentKind::Scr
                    | ComponentKind::Triac
                    | ComponentKind::Ldr { .. }
                    | ComponentKind::Lamp { .. }
                    | ComponentKind::Buzzer { .. }
                    | ComponentKind::DcMotor { .. }
                    | ComponentKind::Thermistor { .. }
                    | ComponentKind::Fuse { .. }
                    | ComponentKind::BridgeRectifier
                    | ComponentKind::Tl431
                    | ComponentKind::Subcircuit(_)
                    | ComponentKind::RgbLed { .. }
                    | ComponentKind::DipSwitch { .. }
                    | ComponentKind::Hc4051 { .. }
            )
        })
}

/// The text of a circuit file holding `schematic`.
///
/// # Errors
///
/// If the circuit cannot be written as RON.
pub fn to_string(schematic: &Schematic) -> Result<String, DbrError> {
    let doc = DbrOut {
        format: FORMAT_TAG,
        version: if needs_version_2(schematic) {
            CURRENT_VERSION
        } else {
            1
        },
        schematic,
    };
    let config = ron::ser::PrettyConfig::new().struct_names(false);
    ron::ser::to_string_pretty(&doc, config).map_err(DbrError::Serialise)
}

/// The circuit that the text of a circuit file holds.
///
/// # Errors
///
/// If the text is not a Dunbrec circuit, is from a newer version, cannot be
/// parsed, or holds something that cannot be trusted
/// ([`Schematic::check`]).
pub fn from_str(text: &str) -> Result<Schematic, DbrError> {
    let options = ron::Options::default();
    let header: HeaderOnly = options.from_str(text).map_err(DbrError::Parse)?;
    let header = header.0;
    if header.format != FORMAT_TAG {
        return Err(DbrError::WrongFormat(header.format));
    }
    if header.version > CURRENT_VERSION {
        return Err(DbrError::UnsupportedVersion {
            found: header.version,
            supported: CURRENT_VERSION,
        });
    }
    let text = migrate(text, header.version)?;
    let doc: DbrIn = options.from_str(&text).map_err(DbrError::Parse)?;
    let mut schematic = doc.schematic;
    schematic.check().map_err(DbrError::Invalid)?;
    unfile(&mut schematic);
    Ok(schematic)
}

/// A source named like a file lives in that file, never in here: one found
/// here is not taken, as saving it would write wherever its name points. The
/// exception is a program a chip runs as `source:<name>`: before there were
/// projects a source kept in the circuit could be given any name. It stays in
/// the circuit, under a name that is no file's.
fn unfile(s: &mut Schematic) {
    let filed: Vec<String> = s
        .sources
        .keys()
        .filter(|name| source_language_of(name).is_some())
        .cloned()
        .collect();
    for name in filed {
        let Some(file) = s.sources.remove(&name) else {
            continue;
        };
        let reference = format!("{SOURCE_PREFIX}{name}");
        let runs_it = |c: &Component| match &c.kind {
            ComponentKind::Mcu { firmware, .. } => firmware.trim() == reference,
            _ => false,
        };
        if !s.components.iter().any(runs_it) {
            continue;
        }
        let plain = name.trim().replace('.', "_");
        let mut new = plain.clone();
        let mut n = 2;
        while s.sources.contains_key(&new) {
            new = format!("{plain}{n}");
            n += 1;
        }
        for c in &mut s.components {
            if runs_it(c)
                && let ComponentKind::Mcu { firmware, .. } = &mut c.kind
            {
                *firmware = format!("{SOURCE_PREFIX}{new}");
            }
        }
        s.sources.insert(new, file);
    }
}

/// Write `schematic` to the circuit file at `path`.
///
/// # Errors
///
/// As [`to_string`], and if the file cannot be written.
pub fn save(schematic: &Schematic, path: impl AsRef<Path>) -> Result<(), DbrError> {
    let text = to_string(schematic)?;
    crate::safe::write(path, text)?;
    Ok(())
}

/// The circuit in the file at `path`.
///
/// # Errors
///
/// If the file cannot be read, is too large or is not text, and as
/// [`from_str`].
pub fn load(path: impl AsRef<Path>) -> Result<Schematic, DbrError> {
    from_str(&read_text(path, MOST_CIRCUIT)?)
}

/// Upgrade a document from `version` to [`CURRENT_VERSION`]. A version 1
/// document is a version 2 one with no bus, so there is nothing to do yet; future format changes add a
/// step here.
fn migrate(text: &str, version: u32) -> Result<Cow<'_, str>, DbrError> {
    match version {
        1 | CURRENT_VERSION => Ok(Cow::Borrowed(text)),
        other => Err(DbrError::UnknownVersion(other)),
    }
}

/// Deserialises just `format` and `version`, ignoring the rest of the document.
struct HeaderOnly(Header);

impl<'de> Deserialize<'de> for HeaderOnly {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Loose {
            format: String,
            version: u32,
            #[allow(dead_code)]
            schematic: serde::de::IgnoredAny,
        }
        let l = Loose::deserialize(d)?;
        Ok(HeaderOnly(Header {
            format: l.format,
            version: l.version,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::{
        ComponentKind, DeviceModel, ModelKind, Point, Polarity, Rotation, Waveform,
    };
    use std::fs;

    fn sample() -> Schematic {
        let mut s = Schematic::new();
        s.add_component(
            ComponentKind::VoltageSource {
                waveform: Waveform::Sine {
                    offset: 0.0,
                    amplitude: 1.0,
                    frequency: 1e3,
                    delay: 0.0,
                    damping: 0.0,
                    phase: 0.0,
                },
            },
            Point::new(0, 0),
        );
        let q = s.add_component(
            ComponentKind::Bjt {
                polarity: Polarity::N,
                model: "Q2N3904".into(),
            },
            Point::new(10, 0),
        );
        s.component_mut(q).unwrap().rotation = Rotation::R180;
        s.add_component(
            ComponentKind::Resistor { resistance: 4.7e3 },
            Point::new(5, -5),
        );
        s.add_component(ComponentKind::Ground, Point::new(0, 4));
        s.add_wire(Point::new(0, -2), Point::new(3, -5));
        s.add_label("VOUT", Point::new(12, -2));
        s.models
            .insert(DeviceModel::new("Q2N3904", ModelKind::Npn).with("BF", 300.0));
        s
    }

    #[test]
    fn round_trip() {
        let s = sample();
        let text = to_string(&s).unwrap();
        let back = from_str(&text).unwrap();
        assert_eq!(s, back);
        // Ids keep counting after reload.
        let mut back = back;
        let id = back.add_wire(Point::new(0, 0), Point::new(1, 0));
        assert!(s.components.iter().all(|c| c.id.0 != id.0));
    }

    #[test]
    fn source_files_round_trip_and_old_files_load_without_them() {
        use dunbrec_core::{SourceFile, SourceLanguage};
        let mut s = sample();
        s.sources.insert(
            "blink".into(),
            SourceFile {
                language: SourceLanguage::Asm,
                text: "loop: rjmp loop ; \"quoted\"
  nop
"
                .into(),
            },
        );
        let text = to_string(&s).unwrap();
        assert!(text.contains("blink"));
        assert_eq!(from_str(&text).unwrap(), s);

        // A file saved before sources existed has no `sources` entry.
        let plain = to_string(&sample()).unwrap();
        let old: String = plain
            .lines()
            .filter(|l| !l.trim_start().starts_with("sources:"))
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        assert!(!old.contains("sources"));
        assert_eq!(from_str(&old).unwrap(), sample());
    }

    #[test]
    fn sources_named_like_files_are_not_taken_from_a_circuit_file() {
        use dunbrec_core::{SourceFile, SourceLanguage};
        let mut s = sample();
        for name in [
            "main.asm",
            "../up/x.ino",
            r"C:\x.cpp",
            r"\\host\share\x.s",
            "A.INO ",
        ] {
            s.sources.insert(
                name.into(),
                SourceFile {
                    language: SourceLanguage::Cpp,
                    text: "planted".into(),
                },
            );
        }
        let loaded = from_str(&to_string(&s).unwrap()).unwrap();
        assert!(loaded.sources.is_empty(), "{:?}", loaded.sources);
        assert_eq!(loaded.components, s.components);
    }

    #[test]
    fn the_temperature_is_saved_only_when_one_was_chosen() {
        let mut s = Schematic::new();
        let text = to_string(&s).unwrap();
        assert!(!text.contains("temperature"), "{text}");
        assert_eq!(from_str(&text).unwrap().temperature, None);
        s.temperature = Some(85.0);
        let text = to_string(&s).unwrap();
        assert_eq!(from_str(&text).unwrap().temperature, Some(85.0));
        s.temperature = Some(5000.0);
        assert!(s.check().is_err());
        s.temperature = Some(-400.0);
        assert!(s.check().is_err());
        s.temperature = Some(-40.0);
        assert!(s.check().is_ok());
        assert_eq!(dunbrec_core::build_netlist(&s).temperature, Some(-40.0));
    }

    #[test]
    fn the_speed_is_saved_only_when_one_was_chosen() {
        let mut s = sample();
        let text = to_string(&s).unwrap();
        assert!(!text.contains("speed:"), "{text}");
        assert_eq!(from_str(&text).unwrap().speed, None);
        s.speed = Some(0.01);
        let text = to_string(&s).unwrap();
        assert_eq!(from_str(&text).unwrap().speed, Some(0.01));
        // Nonsense is refused, not run at.
        let bad = text.replace("0.01", "-1.0");
        assert!(bad != text && from_str(&bad).is_err(), "{bad}");
    }

    #[test]
    fn the_chip_is_saved_only_when_it_is_not_the_one_there_always_was() {
        use dunbrec_core::Chip;
        for which in Chip::ALL {
            let mut s = sample();
            let id = s.add_component(
                ComponentKind::Mcu {
                    firmware: "builtin:blink".into(),
                    clock: 16e6,
                    chip: which,
                },
                Point::new(40, 0),
            );
            let text = to_string(&s).unwrap();
            assert_eq!(text.contains("chip"), which != Chip::Atmega328p, "{text}");
            let loaded = from_str(&text).unwrap();
            assert_eq!(
                loaded.component(id).unwrap().kind,
                s.component(id).unwrap().kind
            );
        }
    }

    #[test]
    fn an_old_embedded_source_named_like_a_file_stays_in_the_circuit() {
        use dunbrec_core::{SourceFile, SourceLanguage};
        let mut s = sample();
        let chip = |firmware: &str| ComponentKind::Mcu {
            firmware: firmware.into(),
            clock: 16e6,
            chip: Default::default(),
        };
        let id = s.add_component(chip("source:../main.asm"), Point::new(40, 0));
        for (name, text) in [("../main.asm", "nop"), ("___/main_asm", "other")] {
            s.sources.insert(
                name.into(),
                SourceFile {
                    language: SourceLanguage::Asm,
                    text: text.into(),
                },
            );
        }
        let loaded = from_str(&to_string(&s).unwrap()).unwrap();
        let ComponentKind::Mcu { firmware, .. } = &loaded.component(id).unwrap().kind else {
            panic!("the chip went");
        };
        let name = firmware.strip_prefix("source:").unwrap();
        assert!(source_language_of(name).is_none(), "{name}");
        assert_eq!(loaded.sources[name].text, "nop");
    }

    #[test]
    fn switches_round_trip_and_old_switches_load_as_not_momentary() {
        use dunbrec_core::SwitchForm;
        let mut s = sample();
        s.add_component(
            ComponentKind::MultiSwitch {
                form: SwitchForm::Dpdt,
                thrown: true,
                r_on: 0.01,
                r_off: 1e9,
            },
            Point::new(20, 0),
        );
        s.add_component(
            ComponentKind::Switch {
                closed: true,
                r_on: 0.01,
                r_off: 1e9,
                momentary: true,
            },
            Point::new(30, 0),
        );
        let text = to_string(&s).unwrap();
        assert_eq!(from_str(&text).unwrap(), s);

        // A file saved before push buttons existed has no `momentary` entry.
        let old: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("momentary:"))
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        assert!(!old.contains("momentary"));
        let loaded = from_str(&old).unwrap();
        assert!(loaded.components.iter().any(|c| matches!(
            c.kind,
            ComponentKind::Switch {
                momentary: false,
                closed: true,
                ..
            }
        )));
    }

    #[test]
    fn a_circuit_the_program_could_not_trust_is_refused() {
        let good = to_string(&sample()).unwrap();
        let refused = |changed: String| {
            assert_ne!(changed, good, "nothing was changed");
            matches!(from_str(&changed), Err(DbrError::Invalid(_)))
        };
        // The first x in the file, far away.
        let at = good.find("x: ").unwrap() + 3;
        let end = at + good[at..].find(',').unwrap();
        let far = format!("{}2000000000{}", &good[..at], &good[end..]);
        assert!(refused(far));
        // Two items with one number, and a number with no room after it.
        let mut twice = sample();
        let second = twice.components[1].id;
        twice.components[0].id = second;
        assert!(matches!(
            from_str(&to_string(&twice).unwrap()),
            Err(DbrError::Invalid(_))
        ));
        let mut last = sample();
        last.components[0].id = dunbrec_core::ComponentId(u32::MAX);
        assert!(matches!(
            from_str(&to_string(&last).unwrap()),
            Err(DbrError::Invalid(_))
        ));
        let mut crowded = sample();
        let antenna = ComponentKind::Antenna {
            stations: vec![dunbrec_core::STATIONS[0]; 1000],
        };
        crowded.add_component(antenna, Point::new(50, 50));
        assert!(matches!(
            from_str(&to_string(&crowded).unwrap()),
            Err(DbrError::Invalid(_))
        ));
    }

    #[test]
    fn round_trip_file() {
        let dir = std::env::temp_dir().join(format!("dunbrec-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.dbr");
        save(&sample(), &path).unwrap();
        assert_eq!(load(&path).unwrap(), sample());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_newer_version() {
        let text = to_string(&sample())
            .unwrap()
            .replace("version: 1", "version: 99");
        assert!(matches!(
            from_str(&text),
            Err(DbrError::UnsupportedVersion { found: 99, .. })
        ));
    }

    #[test]
    fn only_a_circuit_with_a_bus_needs_the_newer_version() {
        let mut s = sample();
        assert!(to_string(&s).unwrap().contains("version: 1"));
        s.add_bus(Point::new(0, 0), Point::new(0, 8));
        let text = to_string(&s).unwrap();
        assert!(text.contains("version: 2"));
        assert_eq!(from_str(&text).unwrap(), s);
    }

    #[test]
    fn a_circuit_with_a_newer_part_needs_the_newer_version() {
        let mut s = sample();
        let kind = ComponentKind::Electrolytic {
            capacitance: 1e-4,
            rating: 25.0,
            initial_voltage: None,
        };
        s.add_component(kind, Point::new(40, 40));
        let text = to_string(&s).unwrap();
        assert!(text.contains("version: 2"));
        assert_eq!(from_str(&text).unwrap(), s);
    }

    #[test]
    fn a_circuit_with_a_group_keeps_it() {
        let mut s = sample();
        let parts: Vec<_> = s.components.iter().map(|c| c.id).collect();
        let id = s.add_group("Block", parts, Vec::new(), Vec::new());
        s.groups.iter_mut().find(|g| g.id == id).unwrap().collapsed = true;
        let text = to_string(&s).unwrap();
        assert!(text.contains("version: 2"));
        assert_eq!(from_str(&text).unwrap(), s);
    }

    #[test]
    fn rejects_wrong_format() {
        let text = to_string(&sample())
            .unwrap()
            .replace("\"dunbrec\"", "\"other\"");
        assert!(matches!(from_str(&text), Err(DbrError::WrongFormat(_))));
    }

    #[test]
    fn rejects_garbage() {
        assert!(matches!(from_str("not ron"), Err(DbrError::Parse(_))));
    }
}
