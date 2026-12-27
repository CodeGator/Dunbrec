//! Where Dunbrec keeps the user's files: `CodeGator\Dunbrec` in the roaming application data.

use std::path::PathBuf;

/// The file eframe keeps `file` in. `None`, when Windows names no such folder, leaves eframe to
/// choose, as it does off Windows.
pub(crate) fn storage(file: &str) -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("APPDATA")?);
    Some(
        base.join("CodeGator")
            .join("Dunbrec")
            .join("data")
            .join(file),
    )
}
