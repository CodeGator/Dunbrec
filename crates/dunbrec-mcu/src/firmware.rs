//! Locating and loading firmware named in a schematic.
//!
//! A firmware reference is either `builtin:<name>` (see
//! [`crate::programs`]) or the path of an Intel HEX file.
//!
//! Nothing here, or in the simulator, opens a file a circuit names. Whoever
//! starts a simulation reads them, through [`FirmwareFiles`], and so decides
//! which may be read.

use dunbrec_core::Chip;
use std::io;
use std::path::Path;

use dunbrec_core::files::MOST_FIRMWARE;
use thiserror::Error;

use crate::TooLarge;
use crate::asm_text::AsmError;
use crate::hex::HexError;

pub const BUILTIN_PREFIX: &str = "builtin:";

/// The most build errors listed in one message.
const MAX_BUILD_ERRORS: usize = 5;

/// Why a file that a microcontroller names cannot be had.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FileError {
    #[error("“{0}” is outside the project folder, so it was not used.")]
    Outside(String),
    #[error("“{0}” is on another computer or a device, so it was not used.")]
    Remote(String),
    /// It may be read, but could not be: missing, too large, not text...
    #[error("cannot read {name}: {why}")]
    Unreadable {
        name: String,
        kind: io::ErrorKind,
        why: String,
    },
}

/// What stops a microcontroller from being given a program.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FirmwareError {
    #[error(
        "no firmware selected: choose a demo, a source file or a .hex file in the chip's \
         properties"
    )]
    NothingSelected,
    #[error("there is no built-in program called '{0}'")]
    NoSuchBuiltin(String),
    #[error(
        "{0}: ELF files are not supported; export an Intel HEX file instead (Arduino IDE: \
         Sketch → Export Compiled Binary)"
    )]
    Elf(String),
    #[error(transparent)]
    File(#[from] FileError),
    #[error("{name}: {source}")]
    Hex { name: String, source: HexError },
    #[error(transparent)]
    TooLarge(#[from] TooLarge),
    #[error("no source file selected for this microcontroller")]
    NoSourceSelected,
    #[error("this schematic has no source file called '{0}'")]
    NoSuchSource(String),
    /// An assembly file with errors: all of them, though the message lists
    /// only the first few.
    #[error("{}", build_report(name, errors))]
    Assembly { name: String, errors: Vec<AsmError> },
    #[error(
        "'{0}' is a C++ sketch that has not been built since it last changed: Run builds it, \
         or press Build in its tab"
    )]
    NotBuilt(String),
}

/// A line for each error, as `<name>:<line>:<column>: <problem>`.
fn build_report(name: &str, errors: &[AsmError]) -> String {
    let mut lines: Vec<String> = errors
        .iter()
        .take(MAX_BUILD_ERRORS)
        .map(|e| format!("{name}:{}:{}: {}", e.line, e.column, e.message))
        .collect();
    if errors.len() > MAX_BUILD_ERRORS {
        lines.push(format!("and {} more", errors.len() - MAX_BUILD_ERRORS));
    }
    lines.join("\n")
}

/// Reads the files that microcontrollers name as their firmware.
pub trait FirmwareFiles {
    /// The text of the file a circuit calls `name`, of at most `limit` bytes,
    /// or why it cannot be had. A relative name starts at the circuit's
    /// folder.
    ///
    /// # Errors
    ///
    /// Why the file cannot be had: refused, missing, too large or not text.
    fn read(&self, name: &str, limit: u64) -> Result<String, FileError>;
}

/// No files at all: only built-in programs, and sources the circuit holds,
/// can be run.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFiles;

impl FirmwareFiles for NoFiles {
    fn read(&self, name: &str, _limit: u64) -> Result<String, FileError> {
        Err(FileError::Unreadable {
            name: name.to_string(),
            kind: io::ErrorKind::Unsupported,
            why: "no files can be read here".to_string(),
        })
    }
}

/// Load the flash image a reference names.
///
/// # Errors
///
/// If no firmware or an unknown built-in is named, it is an ELF file, the file
/// cannot be had, or it is not valid Intel HEX.
pub fn load(reference: &str, files: &dyn FirmwareFiles) -> Result<Vec<u8>, FirmwareError> {
    load_for(Chip::Atmega328p, reference, files)
}

/// As [`load`], for a `chip` that need not be the ATmega328P: a built-in
/// program is made for it. A `.hex` file has to have been built for it.
///
/// # Errors
///
/// As [`load`].
pub fn load_for(
    chip: Chip,
    reference: &str,
    files: &dyn FirmwareFiles,
) -> Result<Vec<u8>, FirmwareError> {
    let reference = reference.trim();
    if reference.is_empty() {
        return Err(FirmwareError::NothingSelected);
    }
    if let Some(name) = reference.strip_prefix(BUILTIN_PREFIX) {
        return crate::programs::builtin_for(chip, name)
            .ok_or_else(|| FirmwareError::NoSuchBuiltin(name.to_string()));
    }
    if Path::new(reference)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("elf"))
    {
        return Err(FirmwareError::Elf(reference.to_string()));
    }
    let text = files.read(reference, MOST_FIRMWARE)?;
    crate::hex::parse(&text).map_err(|source| FirmwareError::Hex {
        name: reference.to_string(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Holds one file, and notes what is asked for.
    struct One {
        name: &'static str,
        text: String,
        asked: RefCell<Vec<String>>,
    }

    impl FirmwareFiles for One {
        fn read(&self, name: &str, limit: u64) -> Result<String, FileError> {
            assert_eq!(limit, MOST_FIRMWARE);
            self.asked.borrow_mut().push(name.to_string());
            (name == self.name)
                .then(|| self.text.clone())
                .ok_or_else(|| FileError::Unreadable {
                    name: name.to_string(),
                    kind: io::ErrorKind::NotFound,
                    why: "not there".to_string(),
                })
        }
    }

    #[test]
    fn builtins_and_files() {
        assert!(load("builtin:blink", &NoFiles).is_ok());
        assert_eq!(
            load("builtin:nope", &NoFiles),
            Err(FirmwareError::NoSuchBuiltin("nope".into()))
        );
        assert_eq!(load("  ", &NoFiles), Err(FirmwareError::NothingSelected));

        let image = crate::programs::builtin("fade").unwrap();
        let files = One {
            name: "fade.hex",
            text: crate::hex::write(&image),
            asked: RefCell::default(),
        };
        assert_eq!(load(" fade.hex ", &files).unwrap(), image);
        let unread = |result| matches!(result, Err(FirmwareError::File(_)));
        assert!(unread(load("missing.hex", &files)));
        assert_eq!(
            load("x.elf", &files),
            Err(FirmwareError::Elf("x.elf".into()))
        );
        // Neither a built-in nor an ELF file is asked for.
        load("builtin:blink", &files).unwrap();
        assert_eq!(*files.asked.borrow(), ["fade.hex", "missing.hex"]);
        assert!(unread(load("fade.hex", &NoFiles)));
    }
}
