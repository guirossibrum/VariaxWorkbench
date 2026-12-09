//! Assertions for test processes that opt into an isolated fixture.

use std::path::Path;

pub(crate) fn check(path: &Path) {
    let Some(root) = std::env::var_os("VARIAX_TEST_FIXTURE_ROOT") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    check_under(path, &root);
}

#[cfg(test)]
pub(crate) fn check_unit_log(path: &Path) {
    check_under(path, &std::env::temp_dir());
}

fn check_under(path: &Path, root: &Path) {
    let root = root.canonicalize().expect("test fixture root");
    let path = std::path::absolute(path).expect("absolute test output path");
    assert!(
        !path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir)),
        "test output path traverses a parent"
    );
    let existing = path
        .ancestors()
        .find(|part| part.exists())
        .expect("existing output ancestor");
    assert!(
        existing
            .canonicalize()
            .expect("canonical output ancestor")
            .starts_with(&root),
        "resolved test output escapes fixture: {}",
        path.display()
    );
}
