//! Installs dx's shims in a made-up home folder and runs them as a shell would.
//! The tools behind them are stand-ins, except the system's own git.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::PathBuf;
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
        self.command(&[".config/dx/bin"], name, args)
            .output()
            .unwrap()
    }

    /// A command by its name, with these folders of the home folder first on the `PATH`.
    /// It may use ten seconds of processor time, so an endless call ends as a red test.
    fn command(&self, first: &[&str], name: &str, args: &[&str]) -> Command {
        let home = self.dir.path();
        let mut dirs: Vec<PathBuf> = first.iter().map(|dir| home.join(dir)).collect();
        dirs.extend([home.join(".dx/bin"), home.join("programs")]);
        dirs.extend(["/usr/bin".into(), "/bin".into()]);

        let mut command = Command::new("/bin/sh");
        command
            .args(["-c", "ulimit -t 10; exec \"$@\"", "sh", name])
            .args(args)
            .current_dir(home)
            .env_clear()
            .env("HOME", home)
            .env("PATH", std::env::join_paths(dirs).unwrap());
        command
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

#[test]
fn a_shim_never_runs_itself_when_the_config_folder_has_moved() {
    let home = Home::with(&["--shims"]);
    home.program("just", "echo the real just");

    let output = home
        .command(&[".config/dx/bin"], "just", &[])
        .env("XDG_CONFIG_HOME", home.dir.path().join("moved"))
        .output()
        .unwrap();

    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "the real just\n", "{output:?}");
}

#[test]
fn a_shim_never_runs_itself_when_there_is_no_tool_and_the_config_folder_has_moved() {
    let home = Home::with(&["--shims"]);

    let output = home
        .command(&[".config/dx/bin"], "just", &[])
        .env("XDG_CONFIG_HOME", home.dir.path().join("moved"))
        .output()
        .unwrap();

    let printed = String::from_utf8_lossy(&output.stderr);
    assert!(printed.contains("'just' was not found"), "{output:?}");
}

#[test]
fn a_shim_never_runs_itself_through_a_symlink() {
    let home = Home::with(&["--shims"]);
    home.program("just", "echo the real just");
    let links = home.dir.path().join("links");
    fs::create_dir(&links).unwrap();
    symlink(
        home.dir.path().join(".config/dx/bin/just"),
        links.join("just"),
    )
    .unwrap();

    let output = home.command(&["links"], "just", &[]).output().unwrap();

    let printed = String::from_utf8_lossy(&output.stdout);
    assert_eq!(printed, "the real just\n", "{output:?}");
}

#[test]
fn a_shim_never_runs_itself_when_its_folder_is_on_the_path_twice() {
    let home = Home::with(&["--shims"]);
    home.program("just", "echo the real just");
    symlink(
        home.dir.path().join(".config/dx/bin"),
        home.dir.path().join("same-folder"),
    )
    .unwrap();
    let twice = [".config/dx/bin", "same-folder", ".config/dx/bin"];

    for config in [".config", "moved"] {
        let output = home
            .command(&twice, "just", &[])
            .env("XDG_CONFIG_HOME", home.dir.path().join(config))
            .output()
            .unwrap();

        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed, "the real just\n", "{config}: {output:?}");
    }
}

#[test]
fn a_shim_never_runs_itself_from_the_index() {
    let home = Home::with(&["--shims", "--router-index"]);
    let index = home
        .dir
        .path()
        .join(".local/state/dx/router/command-index.json");
    let mut commands: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&index).unwrap()).unwrap();
    let git = &mut commands["commands"]["git"]["host_path"];
    assert!(git.is_string(), "the index has no git");
    *git = home
        .dir
        .path()
        .join(".config/dx/bin/git")
        .to_str()
        .unwrap()
        .into();
    fs::write(&index, commands.to_string()).unwrap();

    let output = home
        .command(&[".config/dx/bin"], "git", &["--version"])
        .env("XDG_CONFIG_HOME", home.dir.path().join("moved"))
        .output()
        .unwrap();

    let printed = String::from_utf8_lossy(&output.stdout);
    assert!(printed.starts_with("git version "), "{output:?}");
}

#[test]
fn a_shim_runs_a_tool_in_the_current_folder_however_the_path_names_it() {
    let home = Home::with(&["--shims"]);
    home.program("just", "echo the just of this folder");
    fs::rename(
        home.dir.path().join("programs/just"),
        home.dir.path().join("just"),
    )
    .unwrap();
    let shims = home.dir.path().join(".config/dx/bin");
    let shims = shims.display();

    // An empty entry means the current folder.
    for path in [
        format!("{shims}::/usr/bin:/bin"),
        format!("{shims}:/usr/bin:/bin:"),
        format!("{shims}:.:/usr/bin:/bin"),
    ] {
        let output = home
            .command(&[], "just", &[])
            .env("PATH", &path)
            .output()
            .unwrap();

        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed, "the just of this folder\n", "{path}: {output:?}");
    }
}

#[test]
fn a_shim_never_runs_itself_from_its_own_folder() {
    let home = Home::with(&["--shims"]);
    home.program("just", "echo the real just");
    let shims = home.dir.path().join(".config/dx/bin");
    let programs = home.dir.path().join("programs");

    for entry in ["", ".", "../bin"] {
        let path = format!("{entry}:{}:/usr/bin:/bin", programs.display());
        let output = home
            .command(&[], "just", &[])
            .current_dir(&shims)
            .env("PATH", &path)
            .output()
            .unwrap();

        let printed = String::from_utf8_lossy(&output.stdout);
        assert_eq!(printed, "the real just\n", "{path}: {output:?}");
    }
}
