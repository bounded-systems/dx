//! Records a made-up repository in a made-up home folder, then shows and verifies the record.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

struct Recorded {
    dir: TempDir,
}

impl Recorded {
    /// A repository with one commit, and its record.
    fn new() -> Self {
        let recorded = Self {
            dir: TempDir::new().unwrap(),
        };
        fs::create_dir(recorded.dir.path().join("home")).unwrap();

        let repo = git2::Repository::init(recorded.repo()).unwrap();
        let author = git2::Signature::now("Test", "test@example.com").unwrap();
        let tree = repo.index().unwrap().write_tree().unwrap();
        let tree = repo.find_tree(tree).unwrap();
        repo.commit(Some("HEAD"), &author, &author, "Start", &tree, &[])
            .unwrap();

        let output = recorded.run(&["record"]);
        assert!(output.status.success(), "{output:?}");
        recorded
    }

    fn repo(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_dx-provenance"))
            .args(args)
            .current_dir(self.repo())
            .env("HOME", self.dir.path().join("home"))
            .output()
            .unwrap()
    }
}

#[test]
fn strict_verify_passes_when_nothing_changed() {
    let recorded = Recorded::new();

    let output = recorded.run(&["verify", "--strict"]);

    assert!(output.status.success(), "{output:?}");
}

#[test]
fn strict_verify_fails_when_the_repository_cannot_be_read() {
    let recorded = Recorded::new();
    fs::write(recorded.repo().join(".git/HEAD"), "not a commit\n").unwrap();

    let output = recorded.run(&["verify", "--strict"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(
        printed.contains("Git state could not be read"),
        "{output:?}"
    );
}

#[test]
fn strict_verify_fails_when_there_is_no_repository() {
    let recorded = Recorded::new();
    fs::rename(
        recorded.repo().join(".git"),
        recorded.dir.path().join("away"),
    )
    .unwrap();

    let output = recorded.run(&["verify", "--strict"]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(
        printed.contains("Git state could not be read"),
        "{output:?}"
    );
}

#[test]
fn show_takes_the_format_before_and_after_the_verb() {
    let recorded = Recorded::new();

    for args in [["show", "--format", "json"], ["--format", "json", "show"]] {
        let output = recorded.run(&args);

        assert!(output.status.success(), "{output:?}");
        let record: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(record["version"], "1.0", "{output:?}");
    }
}
