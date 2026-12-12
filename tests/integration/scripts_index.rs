use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

const HEADER: &str = "| Script | Purpose | Group | Issue | Used by | Inputs | Status |";

fn validate(index: &str, entries: &BTreeSet<String>) -> Result<(), String> {
    let mut lines = index.lines();
    if !lines.any(|line| line == HEADER) {
        return Err("missing index header".into());
    }
    let separator = lines.next().ok_or("missing table separator")?;
    if !separator.starts_with("| --- |") {
        return Err("invalid table separator".into());
    }
    let mut indexed = BTreeSet::new();
    for line in lines.take_while(|line| line.starts_with('|')) {
        let cells: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
        if cells.len() != 7 || cells.iter().any(|cell| cell.is_empty()) {
            return Err(format!("invalid or empty table cell: {line}"));
        }
        let name = cells[0].trim_matches('`');
        if !indexed.insert(name.to_owned()) {
            return Err(format!("duplicate entry: {name}"));
        }
        if ![
            "verify", "oracle", "extract", "generate", "emulator", "tool",
        ]
        .contains(&cells[2])
        {
            return Err(format!("unknown group: {}", cells[2]));
        }
        if cells[6] != "active" && cells[6] != "retire candidate" {
            let target = cells[6]
                .strip_prefix("superseded by ")
                .ok_or_else(|| format!("unknown status: {}", cells[6]))?
                .trim_matches('`');
            if target == name || !entries.contains(target) {
                return Err(format!("invalid successor: {target}"));
            }
        }
        if cells[5] != "committed"
            && !(cells[5].starts_with("local-only (")
                && cells[5].ends_with(')')
                && cells[5].len() > "local-only ()".len())
        {
            return Err(format!("invalid inputs: {}", cells[5]));
        }
    }
    if &indexed != entries {
        return Err(format!(
            "missing rows: {:?}; stale rows: {:?}",
            entries.difference(&indexed).collect::<Vec<_>>(),
            indexed.difference(entries).collect::<Vec<_>>()
        ));
    }
    Ok(())
}

fn script_entries(scripts: &Path) -> io::Result<BTreeSet<String>> {
    let mut entries = BTreeSet::new();
    for entry in fs::read_dir(scripts)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .expect("script name must be UTF-8");
        if (name == "__pycache__" && entry.file_type()?.is_dir()) || name.ends_with(".pyc") {
            continue;
        }
        entries.insert(name);
    }
    Ok(entries)
}

#[test]
fn repository_script_index_is_complete() {
    let scripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts");
    let entries = script_entries(&scripts).unwrap();
    let index = fs::read_to_string(scripts.join("README.md")).unwrap();
    validate(&index, &entries).unwrap();
}

#[test]
fn ignores_python_caches_but_detects_added_and_removed_scripts() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("one.py"), "").unwrap();
    fs::create_dir(dir.path().join("__pycache__")).unwrap();
    fs::write(dir.path().join("one.pyc"), "").unwrap();
    let table = format!(
        "{HEADER}\n| --- | --- | --- | --- | --- | --- | --- |\n| `one.py` | Does work. | tool | #1 | manual | committed | active |\n"
    );
    assert!(validate(&table, &script_entries(dir.path()).unwrap()).is_ok());
    fs::write(dir.path().join("new.py"), "").unwrap();
    assert!(validate(&table, &script_entries(dir.path()).unwrap()).is_err());
    fs::remove_file(dir.path().join("new.py")).unwrap();
    fs::remove_file(dir.path().join("one.py")).unwrap();
    assert!(validate(&table, &script_entries(dir.path()).unwrap()).is_err());
}

#[test]
fn rejects_missing_stale_empty_and_unknown_values() {
    let entries = BTreeSet::from(["one.py".to_owned()]);
    let table = format!(
        "{HEADER}\n| --- | --- | --- | --- | --- | --- | --- |\n| `one.py` | Does work. | tool | #1 | manual | committed | active |\n"
    );
    assert!(validate(&table, &entries).is_ok());
    assert!(validate(&table, &BTreeSet::from(["other.py".to_owned()])).is_err());
    assert!(validate(&table, &BTreeSet::new()).is_err());
    for value in ["Does work.", "tool", "#1", "manual", "committed", "active"] {
        assert!(
            validate(&table.replacen(value, "", 1), &entries).is_err(),
            "empty {value}"
        );
    }
    assert!(validate(&table.replace("| tool |", "| unknown |"), &entries).is_err());
    assert!(validate(&table.replace("| active |", "| unknown |"), &entries).is_err());
    assert!(
        validate(
            &table.replace("| active |", "| superseded by missing.py |"),
            &entries
        )
        .is_err()
    );
    assert!(
        validate(
            &(table.clone() + table.lines().last().unwrap() + "\n"),
            &entries
        )
        .is_err()
    );
}
