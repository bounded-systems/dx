//! Runs the dx program in made-up repositories with unsaved work, and checks that the work is
//! never lost, and never put away without a printed line that really brings it back.
//! No Nix, no container and no real build is started.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Output};
use tempfile::TempDir;

/// A made-up repository with one commit, and a folder of stand-in programs outside it.
struct Repo {
    dir: TempDir,
}

impl Repo {
    fn new() -> Self {
        let repo = Self {
            dir: TempDir::new().unwrap(),
        };
        for folder in ["home", "programs", "repo"] {
            fs::create_dir(repo.dir.path().join(folder)).unwrap();
        }
        repo.git(&["init", "--quiet"]);
        repo.write("tracked.txt", "old\n");
        repo.write("staged.txt", "old\n");
        repo.write("Justfile", "dx:\n");
        repo.write(".gitignore", ".dx/\n");
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "first"]);
        repo
    }

    /// One tracked file changed, another staged, and one git does not know.
    fn with_unsaved_work() -> Self {
        let repo = Self::new();
        repo.write("tracked.txt", "new\n");
        repo.write("staged.txt", "new\n");
        repo.git(&["add", "staged.txt"]);
        repo.write("untracked.txt", "new\n");
        repo
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join("repo").join(name)
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.file(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.file(name)).unwrap()
    }

    /// Put a shell script first on the `PATH` that dx sees.
    fn program(&self, name: &str, script: &str) {
        let program = self.dir.path().join("programs").join(name);
        fs::write(&program, format!("#!/bin/sh\nset -e\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A command in the repository. Its settings and folders are not the user's own.
    fn command(&self, program: &str) -> Command {
        let home = self.dir.path().join("home");
        let path = std::env::var("PATH").unwrap();
        let mut command = Command::new(program);
        command
            .current_dir(self.dir.path().join("repo"))
            .env(
                "PATH",
                format!("{}:{path}", self.dir.path().join("programs").display()),
            )
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("XDG_DATA_HOME", home.join("data"))
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        for who in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{who}_NAME"), "Test")
                .env(format!("GIT_{who}_EMAIL"), "test@example.com");
        }
        command
    }

    fn git(&self, args: &[&str]) -> String {
        let output = self.command("git").args(args).output().unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn dx(&self, args: &[&str], vars: &[(&str, &str)]) -> Output {
        self.command(env!("CARGO_BIN_EXE_dx"))
            .args(args)
            .envs(vars.iter().copied())
            .output()
            .unwrap()
    }

    fn assert_work_is_there(&self, output: &Output) {
        assert_eq!(
            self.git(&["status", "--porcelain"]),
            "M  staged.txt\n M tracked.txt\n?? untracked.txt\n",
            "{output:?}"
        );
        for name in ["tracked.txt", "staged.txt", "untracked.txt"] {
            assert_eq!(self.read(name), "new\n", "{name}");
        }
    }

    /// Run the `git stash` line that dx printed, as a person would.
    fn run_the_printed_line(&self, output: &Output) -> Output {
        let printed = String::from_utf8_lossy(&output.stderr);
        let line = printed
            .lines()
            .find_map(|line| line.find("git stash").map(|start| &line[start..]))
            .unwrap_or_else(|| panic!("no line that brings the work back in: {printed}"));
        self.command("sh").args(["-c", line]).output().unwrap()
    }
}

#[test]
fn a_shell_that_does_not_open_leaves_the_work_alone() {
    let repo = Repo::with_unsaved_work();

    let output = repo.dx(
        &["run", "shell", "--wip"],
        &[("IN_NIX_SHELL", "impure"), ("DX_DISABLE_AUTOSWITCH", "1")],
    );

    let printed = String::from_utf8_lossy(&output.stderr);
    assert!(printed.contains("Already in devshell"), "{printed}");
    repo.assert_work_is_there(&output);
    assert_eq!(repo.git(&["stash", "list"]), "");
}

#[test]
fn the_line_a_pod_prints_brings_the_work_back_past_a_newer_stash() {
    let repo = Repo::with_unsaved_work();
    repo.program("docker", "exit 0");

    let output = repo.dx(&["run", "pod", "--wip", "--backend", "docker"], &[]);
    assert_eq!(repo.git(&["status", "--porcelain"]), "", "{output:?}");
    repo.write("tracked.txt", "newer\n");
    repo.git(&["stash", "push", "--quiet"]);

    let restored = repo.run_the_printed_line(&output);
    assert!(restored.status.success(), "{restored:?}");
    repo.assert_work_is_there(&restored);
}

#[test]
fn a_command_in_a_container_ends_dx_with_its_own_code() {
    for scope in [&["container"][..], &["pod", "--backend", "docker"]] {
        for code in [0, 7] {
            let repo = Repo::new();
            repo.program("docker", &format!("[ \"$1\" != run ] || exit {code}"));
            let args = [&["run"], scope, &["--", "some-test"]].concat();

            let output = repo.dx(&args, &[]);

            assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
        }
    }
}

#[test]
fn a_build_brings_back_its_own_stash_past_a_newer_one() {
    let repo = Repo::with_unsaved_work();
    repo.program(
        "just",
        "echo newer > tracked.txt\ngit stash push --quiet -m newer",
    );

    let output = repo.dx(&["build", "dx", "--wip"], &[]);

    assert!(output.status.success(), "{output:?}");
    repo.assert_work_is_there(&output);
    let stashes = repo.git(&["stash", "list"]);
    assert!(stashes.contains("newer"), "{stashes}");
}

#[test]
fn a_build_that_cannot_start_brings_the_work_back() {
    let repo = Repo::with_unsaved_work();
    repo.git(&["rm", "--quiet", "Justfile"]);
    repo.git(&["commit", "--quiet", "-m", "no way to build", "Justfile"]);

    let output = repo.dx(&["build", "dx", "--wip"], &[]);

    assert!(!output.status.success(), "{output:?}");
    repo.assert_work_is_there(&output);
}

#[test]
fn a_build_that_blocks_the_way_back_fails_and_prints_a_line_that_works() {
    let repo = Repo::with_unsaved_work();
    repo.program("just", "echo built > tracked.txt");

    let output = repo.dx(&["build", "dx", "--wip"], &[]);

    assert!(!output.status.success(), "{output:?}");
    assert_eq!(repo.read("tracked.txt"), "built\n");
    repo.git(&["checkout", "--quiet", "tracked.txt"]);
    // Git may already have put the new files back, and then says so with an error.
    let restored = repo.run_the_printed_line(&output);
    repo.assert_work_is_there(&restored);
}

#[test]
fn a_build_refuses_a_file_it_could_not_put_back() {
    let repo = Repo::new();
    repo.program("just", "exit 0");
    repo.write("tracked.txt", "staged\n");
    repo.git(&["add", "tracked.txt"]);
    repo.write("tracked.txt", "changed again\n");

    let output = repo.dx(&["build", "dx", "--wip"], &[]);

    assert_eq!(repo.read("tracked.txt"), "changed again\n", "{output:?}");
    assert_eq!(repo.git(&["show", ":tracked.txt"]), "staged\n");
    assert_eq!(repo.git(&["stash", "list"]), "");
    assert!(!output.status.success(), "{output:?}");
    let printed = String::from_utf8_lossy(&output.stderr);
    assert!(printed.contains("tracked.txt"), "{printed}");
}

#[test]
fn a_build_inside_a_build_leaves_the_outer_stash_alone() {
    let repo = Repo::with_unsaved_work();
    repo.git(&["stash", "push", "--quiet", "--include-untracked"]);
    repo.program("just", "exit 0");

    let output = repo.dx(&["build", "dx", "--wip"], &[("DX_BUILD_STASHED", "1")]);

    assert_eq!(repo.git(&["status", "--porcelain"]), "", "{output:?}");
    assert_eq!(repo.git(&["stash", "list"]).lines().count(), 1);
}

#[test]
fn a_build_finds_its_own_stash_when_another_worktree_stashes_at_the_same_moment() {
    let repo = Repo::with_unsaved_work();
    repo.git(&["worktree", "add", "--quiet", "--detach", "../other"]);
    repo.program("just", "exit 0");
    // Right after dx stashes, a second dx does so in the other worktree. The list is shared.
    repo.program(
        "git",
        "PATH=${PATH#*:}\n\
         git \"$@\"\n\
         if [ \"$1 $2 $3\" = \"stash push -u\" ]; then\n\
         cd ../other\n\
         echo other > tracked.txt\n\
         git stash push --quiet -m \"dx-auto-stash-build-$(date +%s)\"\n\
         fi",
    );

    let output = repo.dx(&["build", "dx", "--wip"], &[]);

    assert!(output.status.success(), "{output:?}");
    repo.assert_work_is_there(&output);
    assert_eq!(repo.git(&["stash", "list"]).lines().count(), 2);
}

#[test]
fn a_strict_build_refuses_unsaved_work_and_builds_nothing() {
    let repo = Repo::with_unsaved_work();
    repo.program("just", "touch ../built");

    let output = repo.dx(&["build", "dx", "--strict"], &[]);

    assert!(!output.status.success(), "{output:?}");
    let printed = String::from_utf8_lossy(&output.stderr);
    assert!(
        printed.contains("Git tree is dirty (strict mode)"),
        "{printed}"
    );
    assert!(!repo.dir.path().join("built").exists(), "{printed}");
    repo.assert_work_is_there(&output);
    assert_eq!(repo.git(&["stash", "list"]), "");
}

#[test]
fn a_container_check_that_does_not_exist_yet_does_not_end_well() {
    for option in ["--json", "--sbom", "--security", "--reproducible", "dev"] {
        let repo = Repo::new();

        let output = repo.dx(&["check", "container", option], &[]);

        assert!(!output.status.success(), "{option}: {output:?}");
        let printed = String::from_utf8_lossy(&output.stderr);
        assert!(printed.contains("DXE1010"), "{option}: {printed}");
        assert!(!printed.contains("complete"), "{option}: {printed}");
    }
}

#[test]
fn a_strict_build_of_a_clean_tree_builds() {
    let repo = Repo::new();
    repo.program("just", "touch ../built");

    let output = repo.dx(&["build", "dx", "--strict"], &[]);

    assert!(output.status.success(), "{output:?}");
    assert!(repo.dir.path().join("built").exists(), "{output:?}");
}

#[test]
fn a_strict_build_stops_when_git_cannot_say_if_work_is_unsaved() {
    for reason in ["failing", "other owner", "no repository", "missing"] {
        let repo = Repo::new();
        repo.program("just", "touch ../built");
        let programs = repo.dir.path().join("programs");
        let mut vars = vec![];
        match reason {
            "failing" => repo.program("git", "echo broken >&2\nexit 1"),
            "other owner" => vars.push(("GIT_TEST_ASSUME_DIFFERENT_OWNER", "1")),
            "no repository" => fs::remove_dir_all(repo.file(".git")).unwrap(),
            _ => vars.push(("PATH", programs.to_str().unwrap())),
        }

        let output = repo.dx(&["build", "dx", "--strict"], &vars);

        assert!(!output.status.success(), "{reason}: {output:?}");
        let printed = String::from_utf8_lossy(&output.stderr);
        assert!(
            printed.contains("git could not say whether work is unsaved"),
            "{reason}: {printed}"
        );
        assert!(!repo.dir.path().join("built").exists(), "{reason}");
    }
}

#[test]
fn a_strict_build_sees_new_files_that_git_is_set_to_hide() {
    let repo = Repo::new();
    repo.program("just", "touch ../built");
    repo.git(&["config", "status.showUntrackedFiles", "no"]);
    repo.write("untracked.txt", "new\n");

    let output = repo.dx(&["build", "dx", "--strict"], &[]);

    assert!(!output.status.success(), "{output:?}");
    assert!(!repo.dir.path().join("built").exists(), "{output:?}");
}
