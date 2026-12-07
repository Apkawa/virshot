//! Red-phase unit tests for `open_folder` (TDD): they must COMPILE against
//! the stub module and FAIL until the green step implements directory
//! creation and the opener spawn.

use std::path::Path;
use std::path::PathBuf;

use super::Error;
use super::open_screenshots_folder;

/// Scratch directory under `./.tmp/` (repo root, git-ignored), unique per
/// test and removed when the test ends — same pattern as
/// `capture.tests.rs`; `tempfile` is not a dev-dependency, so no crate is
/// added.
struct ScratchDir {
    path: PathBuf,
}

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let path = PathBuf::from("./.tmp").join(format!("open-folder-test-{tag}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("scratch dir must be creatable");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn open_screenshots_folder_missing_dir_creates_it() {
    let scratch = ScratchDir::new("missing-dir");
    let target = scratch.path().join("screenshots").join("nested");
    assert!(!target.exists(), "precondition: the target must not exist");

    let _ = open_screenshots_folder(&target);

    assert!(
        target.is_dir(),
        "a missing directory must be created before opening"
    );
}

#[test]
fn open_screenshots_folder_existing_dir_is_not_modified() {
    let scratch = ScratchDir::new("existing-dir");
    let target = scratch.path().join("screenshots");
    std::fs::create_dir_all(&target).expect("fixture dir must be creatable");
    let marker = target.join("marker.txt");
    std::fs::write(&marker, b"keep me").expect("marker file must be writable");

    let _ = open_screenshots_folder(&target);

    assert!(target.is_dir(), "an existing directory must remain");
    assert!(
        marker.is_file(),
        "existing folder content must not be touched"
    );
}

#[test]
fn open_screenshots_folder_uncreatable_path_returns_typed_error() {
    let scratch = ScratchDir::new("uncreatable");
    // A regular file where a parent directory must be: creation under it can
    // never succeed, so the function must return the creation-failure error.
    let blocker = scratch.path().join("blocker.txt");
    std::fs::write(&blocker, b"not a directory").expect("blocker must be writable");
    let target = blocker.join("screenshots");

    let result = open_screenshots_folder(&target);

    let err = result.expect_err("creation under a regular file must fail, not succeed");
    assert!(
        matches!(err, Error::CreateDirectory { .. }),
        "expected the creation-failure variant, got {err:?}"
    );
}
