//! Installs dx's shims in a made-up home folder and runs them as a shell would.
//! The tools behind them are stand-ins, except the system's own git.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::process::{Command, Output};
use tempfile::TempDir;

struct Home {
    dir: TempDir,
}

impl Home {
    /// A home folder with shims, made by `dx build host` with these options.
    fn with(options: &[&str]) -> Self {
        let home = Self {
            dir: TempDir::new().unwrap(),
        };
        // Where `dx env init` puts dx.
        let bin = home.dir.path().join(".dx/bin");
        fs::create_dir_all(&bin).unwrap();
        symlink(env!("CARGO_BIN_EXE_dx"), bin.join("dx")).unwrap();
        fs::create_dir(home.dir.path().join("programs")).unwrap();

        let mut args = vec!["build", "host"];
        args.extend(options);
        let output = home.run("dx", &args);
        assert!(output.status.success(), "{output:?}");
        home
    }

    fn program(&self, name: &str, script: &str) {
        let program = self.dir.path().join("programs").join(name);
        fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Run a command by its name, with the shims first on the `PATH`.
    fn run(&self, name: &str, args: &[&str]) -> Output {
        let home = self.dir.path();
        Command::new("/usr/bin/env")
            .arg(name)
            .args(args)
            .current_dir(home)
            .env_clear()
            .env("HOME", home)
            .env(
                "PATH",
                format!(
                    "{}:{}:{}:/usr/bin:/bin",
                    home.join(".config/dx/bin").display(),
                    home.join(".dx/bin").display(),
                    home.join("programs").display()
                ),
            )
            .output()
            .unwrap()
    }
}

#[test]
fn a_shim_runs_its_tool_with_the_same_words_and_the_same_end() {
    let home = Home::with(&["--shims"]);
    home.program("just", "printf '<%s>' \"$@\"\nexit 7");

    let output = home.run("just", &["--verbose", "two words", "--", "--help"]);

    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "<--verbose><two words><--><--help>", "{output:?}");
    assert_eq!(output.status.code(), Some(7), "{output:?}");
}

#[test]
fn a_tool_behind_a_shim_can_use_another_shim() {
    let home = Home::with(&["--shims"]);
    home.program("just", "cargo build");
    home.program("cargo", "echo \"cargo got $1\"");

    let output = home.run("just", &[]);

    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "cargo got build\n", "{output:?}");
}

#[test]
fn a_shim_runs_the_tool_from_the_index() {
    let home = Home::with(&["--shims", "--router-index"]);

    let output = home.run("git", &["--version"]);

    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(printed.starts_with("git version "), "{output:?}");
}

#[test]
fn a_shim_without_its_tool_says_so_and_ends() {
    let home = Home::with(&["--shims"]);

    let output = home.run("just", &[]);

    assert!(!output.status.success(), "{output:?}");
    let printed = String::from_utf8_lossy(&output.stderr);
    assert!(printed.contains("'just' was not found"), "{output:?}");
}
