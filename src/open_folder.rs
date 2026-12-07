//! Open the screenshots folder in the OS file manager (task
//! `2026-12-07_tray-open-screenshots`; the tray "Open screenshots folder"
//! action, docs/spec.md §4.5).
//!
//! [`open_screenshots_folder`] creates the directory when missing and then
//! spawns the platform file manager on it (Windows `explorer`, Linux
//! `xdg-open`) without waiting for the child — only a spawn failure is an
//! error (explorer.exe often exits non-zero even on success).

use std::path::Path;
use std::path::PathBuf;
use std::process::Command;

/// Typed failures of [`open_screenshots_folder`]: directory-creation failure
/// and opener-spawn failure, each carrying the `std::io::Error` source.
/// Callers log and keep running — errors are values, not panics.
#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    /// `create_dir_all` failed for `path`.
    #[error("failed to create the screenshots directory {path}: {source}")]
    CreateDirectory {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The OS file manager could not be spawned.
    #[error("failed to open the screenshots folder in the file manager: {source}")]
    SpawnOpener { source: std::io::Error },
}

/// Creates `path` if it does not exist, then opens it with the OS file
/// manager (Windows `explorer`, Linux `xdg-open`). The opener is spawned
/// and NOT waited on — explorer.exe often exits non-zero even on success,
/// so only a spawn failure is an error.
///
/// Failure modes: directory creation returns [`Error::CreateDirectory`];
/// spawning the opener returns [`Error::SpawnOpener`]; never panics.
pub(crate) fn open_screenshots_folder(path: &Path) -> Result<(), Error> {
    std::fs::create_dir_all(path).map_err(|source| Error::CreateDirectory {
        path: path.to_path_buf(),
        source,
    })?;

    #[cfg(windows)]
    let mut command = Command::new("explorer");
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    #[cfg(any(windows, target_os = "linux"))]
    command.arg(path);
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        // The project ships Windows and Linux only; keep other targets
        // compile-safe with a typed error rather than a silent no-op.
        return Err(Error::SpawnOpener {
            source: std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "no file manager opener for this platform (virshot ships Windows and Linux only)",
            ),
        });
    }

    #[cfg(any(windows, target_os = "linux"))]
    command
        .spawn()
        .map_err(|source| Error::SpawnOpener { source })?;
    Ok(())
}

#[cfg(test)]
#[path = "open_folder.tests.rs"]
mod tests;
