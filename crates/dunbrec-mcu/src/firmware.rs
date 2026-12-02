//! Locating and loading firmware named in a schematic.
//!
//! A firmware reference is either `builtin:<name>` (see
//! [`crate::programs`]) or the path of an Intel HEX file.
//!
//! Nothing here, or in the simulator, opens a file a circuit names. Whoever
//! starts a simulation reads them, through [`FirmwareFiles`], and so decides
//! which may be read.

use std::path::Path;

use dunbrec_core::files::MOST_FIRMWARE;

pub const BUILTIN_PREFIX: &str = "builtin:";

/// Reads the files that microcontrollers name as their firmware.
pub trait FirmwareFiles {
    /// The text of the file a circuit calls `name`, of at most `limit` bytes,
    /// or why it cannot be had. A relative name starts at the circuit's
    /// folder.
    ///
    /// # Errors
    ///
    /// Why the file cannot be had: refused, missing, too large or not text.
    fn read(&self, name: &str, limit: u64) -> Result<String, String>;
}

/// No files at all: only built-in programs, and sources the circuit holds,
/// can be run.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoFiles;

impl FirmwareFiles for NoFiles {
    fn read(&self, name: &str, _limit: u64) -> Result<String, String> {
        Err(format!("cannot read {name}: no files can be read here"))
    }
}

/// Load the flash image a reference names.
///
/// # Errors
///
/// If no firmware or an unknown built-in is named, it is an ELF file, the file
/// cannot be had, or it is not valid Intel HEX.
pub fn load(reference: &str, files: &dyn FirmwareFiles) -> Result<Vec<u8>, String> {
    let reference = reference.trim();
    if reference.is_empty() {
        return Err(
            "no firmware selected: choose a demo, a source file or a .hex file in \
                    the chip's properties"
                .into(),
        );
    }
    if let Some(name) = reference.strip_prefix(BUILTIN_PREFIX) {
        return crate::programs::builtin(name)
            .ok_or_else(|| format!("there is no built-in program called '{name}'"));
    }
    if Path::new(reference)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("elf"))
    {
        return Err(format!(
            "{reference}: ELF files are not supported; export an Intel HEX file instead \
             (Arduino IDE: Sketch → Export Compiled Binary)"
        ));
    }
    let text = files.read(reference, MOST_FIRMWARE)?;
    crate::hex::parse(&text).map_err(|e| format!("{reference}: {e}"))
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
        fn read(&self, name: &str, limit: u64) -> Result<String, String> {
            assert_eq!(limit, MOST_FIRMWARE);
            self.asked.borrow_mut().push(name.to_string());
            (name == self.name)
                .then(|| self.text.clone())
                .ok_or_else(|| format!("cannot read {name}"))
        }
    }

    #[test]
    fn builtins_and_files() {
        assert!(load("builtin:blink", &NoFiles).is_ok());
        assert!(load("builtin:nope", &NoFiles).unwrap_err().contains("nope"));
        assert!(load("  ", &NoFiles).unwrap_err().contains("no firmware"));

        let image = crate::programs::builtin("fade").unwrap();
        let files = One {
            name: "fade.hex",
            text: crate::hex::write(&image),
            asked: RefCell::default(),
        };
        assert_eq!(load(" fade.hex ", &files).unwrap(), image);
        assert!(
            load("missing.hex", &files)
                .unwrap_err()
                .contains("cannot read")
        );
        assert!(load("x.elf", &files).unwrap_err().contains("ELF"));
        // Neither a built-in nor an ELF file is asked for.
        load("builtin:blink", &files).unwrap();
        assert_eq!(*files.asked.borrow(), ["fade.hex", "missing.hex"]);
        assert!(
            load("fade.hex", &NoFiles)
                .unwrap_err()
                .contains("cannot read")
        );
    }
}
