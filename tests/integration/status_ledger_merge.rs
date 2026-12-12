use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

const STATUS: &str = include_str!("../../docs/status.md");
const HEADINGS: [&str; 6] = [
    "Verified on the owner's rig",
    "Verified offline, hardware still pending",
    "Documentation",
    "Test builds",
    "Gates and switches",
    "Still open on the hardware ledger",
];

fn sections(markdown: &str) -> Vec<(&str, &str)> {
    assert!(!markdown.lines().any(|line| {
        line.starts_with("<<<<<<< ") || line == "=======" || line.starts_with(">>>>>>> ")
    }));
    let mut sections = Vec::new();
    for part in markdown.split("\n## ").skip(1) {
        let (heading, body) = part.split_once('\n').expect("section body");
        sections.push((heading, body));
    }
    sections
}

#[test]
fn status_sections_and_concurrent_additions_survive_union() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let attr = Command::new("git")
        .args(["check-attr", "merge", "--", "docs/status.md"])
        .current_dir(root)
        .output()
        .expect("git check-attr");
    assert!(attr.status.success());
    assert_eq!(
        String::from_utf8(attr.stdout).unwrap().trim(),
        "docs/status.md: merge: union"
    );

    let original = sections(STATUS);
    assert_eq!(
        original
            .iter()
            .map(|(heading, _)| *heading)
            .collect::<Vec<_>>(),
        HEADINGS
    );
    assert!(original.iter().all(|(_, body)| !body.trim().is_empty()));
    let anchor = "## Verified offline, hardware still pending\n";
    assert_eq!(STATUS.matches(anchor).count(), 1);
    let ours = STATUS.replacen(
        anchor,
        &format!("{anchor}\n- Lane A: offline evidence.\n"),
        1,
    );
    let theirs = STATUS.replacen(
        anchor,
        &format!("{anchor}\n- Lane B: offline evidence.\n"),
        1,
    );
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "status-union-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&dir).unwrap();
    let current = dir.join("current");
    let base = dir.join("base");
    let other = dir.join("other");
    fs::write(&current, ours).unwrap();
    fs::write(&base, STATUS).unwrap();
    fs::write(&other, theirs).unwrap();
    let result = Command::new("git")
        .arg("merge-file")
        .arg("--union")
        .args([&current, &base, &other])
        .status()
        .expect("git merge-file");
    assert!(result.success());
    let merged = fs::read_to_string(&current).unwrap();
    fs::remove_dir_all(dir).unwrap();
    let parsed = sections(&merged);
    assert_eq!(
        parsed
            .iter()
            .map(|(heading, _)| *heading)
            .collect::<Vec<_>>(),
        HEADINGS
    );
    let offline = parsed
        .iter()
        .find(|(heading, _)| *heading == HEADINGS[1])
        .unwrap()
        .1;
    for item in ["- Lane A: offline evidence.", "- Lane B: offline evidence."] {
        assert_eq!(offline.matches(item).count(), 1);
    }
}
