//! Launch the existing paired shell fixture in separate processes with one data root.
use serde_json::Value;
use std::{fs, path::Path, process::Command};

#[test]
fn build_591_paired_shell_log_explains_recovery_in_two_processes() {
    let data = tempfile::tempdir().unwrap();
    let prior_name = "download-30-0-previous-run-330.vwb";
    let prior_folder = data.path().join("variax-library-snapshots/backups");
    fs::create_dir_all(&prior_folder).unwrap();
    let prior_library = variax_workbench::bundle::BundleFile::new_default_bundle().unwrap();
    let prior_path = prior_folder.join(prior_name);
    fs::write(&prior_path, prior_library.as_bytes()).unwrap();

    let (_, module) = module_path!().split_once("::").unwrap();
    let fixture = format!(
        "{}::late_guitar_sweep_and_preset_follow_keep_the_shared_sidebar_bank",
        module.strip_suffix("::build_591_log").unwrap()
    );
    let mut sessions = std::collections::BTreeSet::new();
    let mut seen_files = std::collections::BTreeSet::new();
    for _ in 0..2 {
        let output = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &fixture, "--nocapture"])
            .env("VARIAX_TEST_SHARED_EDITOR_RIG", data.path())
            .env("VARIAX_WORKBENCH_DATA_DIR", data.path())
            .env("XDG_RUNTIME_DIR", data.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );

        let trace = data.path().join("trace");
        let files: std::collections::BTreeSet<_> = fs::read_dir(&trace)
            .expect("#324/#327 paired fixture must write its trace")
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "jsonl"))
            .collect();
        let new_files: Vec<_> = files.difference(&seen_files).collect();
        assert_eq!(new_files.len(), 1, "one trace per process");
        assert!(sessions.insert(check_session(new_files[0], prior_name)));
        seen_files = files;
    }
    assert_eq!(sessions.len(), 2);
    assert_eq!(fs::read(prior_path).unwrap(), prior_library.as_bytes());
}

fn check_session(path: &Path, prior_name: &str) -> String {
    let text = fs::read_to_string(path).unwrap();
    let events: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let session_id = events[0]["session_id"].as_str().unwrap();
    assert!(events.iter().all(|row| row["session_id"] == session_id));
    for row in events
        .iter()
        .filter(|row| row["category"] == "queue_overflow")
    {
        for severity in ["info", "warn", "error", "critical"] {
            assert_eq!(row["dropped_by_severity"][severity], 0, "{row}");
        }
    }
    let connection = |endpoint, stage, outcome| {
        move |row: &Value| {
            row["category"] == "connection"
                && row["endpoint"] == endpoint
                && row["stage"] == stage
                && row["outcome"] == outcome
        }
    };
    let roots: Vec<_> = events
        .iter()
        .filter(|row| connection("workbench", "startup", "started")(row))
        .collect();
    assert_eq!(roots.len(), 1);
    let root = &roots[0]["operation"];
    assert!(root.is_u64());
    assert!(roots[0].get("parent_operation").is_none());
    assert!(events.iter().any(|row| {
        connection("podxt", "sweep", "fresh_library")(row) && row["parent_operation"] == *root
    }));

    let mut story = events.iter();
    let mut next = |description, predicate: &dyn Fn(&Value) -> bool| {
        story
            .find(|row| predicate(row))
            .unwrap_or_else(|| panic!("missing or out of order: {description}"))
    };
    let retry = connection("variax", "sweep", "retry_scheduled");
    let first = next("#324 first incomplete preflight retry", &retry);
    let second = next("#324 second incomplete preflight retry", &retry);
    for (event, attempt) in [(first, 2), (second, 3)] {
        assert_eq!(event["reason"], "identity_incomplete_second_reply");
        assert_eq!(event["retry"]["attempt"], attempt);
        assert!(event["retry"]["delay_ms"].as_u64().unwrap() > 0);
        assert_eq!(event["parent_operation"], *root);
    }
    assert_ne!(first["operation"], second["operation"]);

    let fresh_outcome = connection("variax", "sweep", "fresh_library");
    let fresh = next("#324/#327 fresh library after retries", &fresh_outcome);
    let acquisition = &fresh["operation"];
    assert_eq!(fresh["parent_operation"], *root);
    assert_ne!(*acquisition, first["operation"]);
    assert_ne!(*acquisition, second["operation"]);
    assert_eq!(events.iter().filter(|row| fresh_outcome(row)).count(), 1);
    let release_on = |operation: &Value| {
        events
            .iter()
            .position(|row| {
                row["operation"] == *operation
                    && row["observation"]["stage"] == "Release"
                    && row["observation"]["outcome"] == "Succeeded"
            })
            .expect("#324/#327 checked release for the same operation")
    };
    assert!(
        release_on(acquisition)
            < events
                .iter()
                .position(|row| std::ptr::eq(row, fresh))
                .unwrap()
    );
    next("#327 publication after checked fetch", &|row| {
        connection("variax", "publication", "verified")(row) && row["operation"] == *acquisition
    });

    let loss = next("#324 verification lost while relay is present", &|row| {
        connection("variax", "verification", "unverified")(row)
            && row["reason"] == "identity_silent"
    });
    assert_eq!(loss["parent_operation"], *root);
    assert_ne!(loss["operation"], *acquisition);
    let waiting = next("#327 Follow waiting on incomplete identity", &|row| {
        connection("variax", "follow", "waiting_for_verification")(row)
            && row["reason"] == "identity_incomplete"
    });
    let follow = &waiting["operation"];
    assert!(waiting["parent_operation"].is_u64());
    let retry = next("#327 Follow schedules retry", &|row| {
        connection("variax", "follow", "retry_scheduled")(row) && row["operation"] == *follow
    });
    assert_eq!(retry["reason"], "identity_incomplete");
    let check = next("#324 recheck is a child of the Follow miss", &|row| {
        connection("variax", "verification", "verified")(row) && row["parent_operation"] == *follow
    });
    assert_ne!(check["operation"], *follow);
    let publication = next("#324/#327 recheck publishes verified connection", &|row| {
        connection("variax", "publication", "verified")(row) && row["reason"] == "verification_lost"
    });
    let resumed = next("#327 Follow resumes after checked verification", &|row| {
        connection("variax", "follow", "resumed")(row)
            && row["caused_by"] == publication["operation"]
    });
    assert_eq!(resumed["parent_operation"], waiting["parent_operation"]);
    assert_ne!(resumed["operation"], *follow);
    let detached = next(
        "#324 confirmed VDI detach",
        &connection("variax", "presence", "detached"),
    );
    assert_eq!(detached["parent_operation"], *root);
    let checked_return = next(
        "#324 verification of returning attachment",
        &connection("variax", "verification", "verified"),
    );
    assert_eq!(checked_return["parent_operation"], *root);
    assert_ne!(checked_return["operation"], loss["operation"]);
    let reused = next(
        "#324/#327 verified RAM reuse",
        &connection("variax", "sweep", "session_library_reused"),
    );
    assert_eq!(reused["parent_operation"], *root);
    assert_eq!(reused["caused_by"], *acquisition);
    assert_ne!(reused["operation"], *acquisition);
    let returned_follow = next(
        "#327 Follow on returning attachment",
        &connection("variax", "follow", "verified"),
    );
    next("#324/#327 checked release at foreground handoff", &|row| {
        row["operation"] == returned_follow["operation"]
            && row["observation"]["stage"] == "Release"
            && row["observation"]["outcome"] == "Succeeded"
    });

    for private in [prior_name, "Saved 2A", "Saved 2B", "8-2.1"] {
        assert!(!text.contains(private));
    }
    session_id.to_owned()
}
