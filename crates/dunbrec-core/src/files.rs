//! Reading files that others have written, which may be of any size.

use std::fs::File;
use std::io::{Error, ErrorKind, Read};
use std::path::Path;

/// The most read of a circuit, a netlist or a KiCad schematic (bytes).
pub const MOST_CIRCUIT: u64 = 32 << 20;
/// The most read of a compiled program: twice what the largest flash image
/// Dunbrec takes comes to as text.
pub const MOST_FIRMWARE: u64 = 20 << 20;
/// The most read of a source file, which is shown in an editor, or of a
/// project file.
pub const MOST_SOURCE: u64 = 4 << 20;

/// The bytes of the file at `path`, unless it holds more than `limit`.
///
/// # Errors
///
/// If the file cannot be opened or read, or holds more than `limit` bytes
/// ([`ErrorKind::FileTooLarge`]).
pub fn read(path: impl AsRef<Path>, limit: u64) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        let why = format!("the file is larger than {} MB", limit >> 20);
        return Err(Error::new(ErrorKind::FileTooLarge, why));
    }
    Ok(bytes)
}

/// [`read`] as text, which it must be.
///
/// # Errors
///
/// As [`read`], and if the file is not UTF-8 text ([`ErrorKind::InvalidData`]).
pub fn read_text(path: impl AsRef<Path>, limit: u64) -> std::io::Result<String> {
    String::from_utf8(read(path, limit)?)
        .map_err(|_| Error::new(ErrorKind::InvalidData, "the file is not text"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_read_up_to_its_limit_and_no_further() {
        let path = std::env::temp_dir().join(format!("dunbrec-read-{}", std::process::id()));
        std::fs::write(&path, "12345").unwrap();
        assert_eq!(read_text(&path, 5).unwrap(), "12345");
        let error = read_text(&path, 4).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::FileTooLarge);
        std::fs::write(&path, [0xff]).unwrap();
        let error = read_text(&path, 4).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
        std::fs::remove_file(&path).unwrap();
    }
}
