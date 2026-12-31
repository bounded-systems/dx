//! Starts a real Nix shell through dx in each way there is, in made-up repositories with unsaved
//! work, and checks that a command runs in that shell and that the work is still there afterwards.
//! It needs Nix, the network and the program `script`, so it runs only when asked for:
//! `cargo test -p dx --test real_nix -- --ignored`

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

/// One way to start a shell. `{dx}` is `dx run shell` and `{say}` the command to run in it.
struct Way {
    name: &'static str,
    line: &'static str,
    /// No command is given, so a shell opens and `{say}` is typed into it, on a terminal.
    open: bool,
}

const fn command(name: &'static str, line: &'static str) -> Way {
    Way {
        name,
        line,
        open: false,
    }
}

const fn open(name: &'static str, line: &'static str) -> Way {
    Way {
        name,
        line,
        open: true,
    }
}

/// `nix develop .#outer` gives the last ones a shell to start from.
const WAYS: &[Way] = &[
    command("a command", "{dx} -- {say}"),
    command("a command, pure", "{dx} --pure -- {say}"),
    command("a command, by profile", "{dx} --profile default -- {say}"),
    command("a command, Warp hook", "{dx} --warpify -- {say}"),
    open("an open shell", "{dx}"),
    open("an open shell, Warp hook", "{dx} --warpify"),
    command(
        "a command from inside a shell",
        "nix develop .#outer --no-write-lock-file -c {dx} -- {say}",
    ),
    open(
        "a switch that was asked for",
        "nix develop .#outer --no-write-lock-file -c {dx} --switch",
    ),
    open(
        "a switch dx makes itself",
        "nix develop .#outer --no-write-lock-file -c {dx}",
    ),
    open(
        "a shell inside a shell",
        "DX_ALLOW_NESTED=1 nix develop .#outer --no-write-lock-file -c {dx}",
    ),
];

/// What `{say}` writes down in the shell while the work is stashed.
const SAID: &str = "inside\nold\nold\nflake.nix\nstaged.txt\ntracked.txt\n";

/// A made-up repository with unsaved work: one tracked file changed, another staged, and one
/// git does not know. The settings and folders its commands see are not the user's own.
struct Repo<'a> {
    dir: TempDir,
    home: &'a Path,
}

impl<'a> Repo<'a> {
    fn new(home: &'a Path) -> Self {
        let repo = Self {
            dir: TempDir::new().unwrap(),
            home,
        };
        fs::create_dir(repo.path("repo")).unwrap();
        repo.git(&["init", "--quiet"]);
        fs::write(repo.path("repo/flake.nix"), flake()).unwrap();
        for name in ["tracked.txt", "staged.txt"] {
            fs::write(repo.path("repo").join(name), "old\n").unwrap();
        }
        repo.git(&["add", "."]);
        repo.git(&["commit", "--quiet", "-m", "first"]);
        for name in ["tracked.txt", "staged.txt", "untracked.txt"] {
            fs::write(repo.path("repo").join(name), "new\n").unwrap();
        }
        repo.git(&["add", "staged.txt"]);
        let say = format!(
            "{{ echo \"$DX_TEST_SHELL\"; cat tracked.txt staged.txt; ls; }} > {}\n",
            repo.path("said").display()
        );
        fs::write(repo.path("say.sh"), say).unwrap();
        repo
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(self.path("repo"))
            .env("HOME", self.home)
            .env("SHELL", "/bin/bash")
            .env("TERM", "xterm")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("DX_TEST_SHELL");
        for kind in ["CONFIG", "CACHE", "STATE", "DATA"] {
            command.env(format!("XDG_{kind}_HOME"), self.home.join(kind));
        }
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

    /// Start a shell this way and return whether it ended well, with all it printed.
    fn start(&self, way: &Way, option: &str) -> (bool, String) {
        let dx = format!("{} run shell {option}", env!("CARGO_BIN_EXE_dx"));
        let say = format!("sh {}", self.path("say.sh").display());
        let line = way.line.replace("{dx}", &dx).replace("{say}", &say);
        let mut command = self.command("timeout");
        if way.open {
            // `script` gives the shell a terminal and types what it reads
            command.args(["600", "script", "-qec", &line, "/dev/null"]);
        } else {
            command.args(["600", "sh", "-c", &line]);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut keys = child.stdin.take().unwrap();
        if way.open {
            keys.write_all(format!("{say}\nexit\n").as_bytes()).unwrap();
        }
        drop(keys);
        let Output {
            status,
            stdout,
            stderr,
        } = child.wait_with_output().unwrap();
        let printed = [stdout, stderr].concat();
        (
            status.success(),
            String::from_utf8_lossy(&printed).replace('\r', ""),
        )
    }

    /// Say what is wrong if the work is not all there, each file as it was left.
    fn work_is_there(&self) -> Result<(), String> {
        let status = self.git(&["status", "--porcelain"]);
        if status != "M  staged.txt\n M tracked.txt\n?? untracked.txt\n" {
            return Err(format!(
                "the work is not there, git status says: {status:?}"
            ));
        }
        for name in ["tracked.txt", "staged.txt", "untracked.txt"] {
            let text = fs::read_to_string(self.path("repo").join(name)).unwrap();
            if text != "new\n" {
                return Err(format!("{name} now holds {text:?}"));
            }
        }
        Ok(())
    }
}

/// A flake with small shells, on the nixpkgs that dx itself is pinned to.
fn flake() -> String {
    let lock = concat!(env!("CARGO_MANIFEST_DIR"), "/../../flake.lock");
    let lock: serde_json::Value = serde_json::from_str(&fs::read_to_string(lock).unwrap()).unwrap();
    let rev = lock["nodes"]["nixpkgs"]["locked"]["rev"].as_str().unwrap();
    format!(
        r#"{{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/{rev}";
  outputs = {{ nixpkgs, ... }}: {{
    devShells = builtins.mapAttrs (_: pkgs: let
      shell = name: pkgs.mkShellNoCC {{ DX_TEST_SHELL = name; }};
    in {{
      pure = shell "inside";
      default = shell "inside";
      outer = shell "outer";
    }}) {{ inherit (nixpkgs.legacyPackages) x86_64-linux aarch64-linux; }};
  }};
}}
"#
    )
}

fn check(way: &Way, home: &Path) -> Result<(), String> {
    let repo = Repo::new(home);

    let (ended_well, printed) = repo.start(way, "");
    let refused = !ended_well && printed.contains("work that is not committed");
    if !refused || repo.path("said").exists() {
        return Err(format!("unsaved work was not refused: {printed}"));
    }
    repo.work_is_there()?;

    let (ended_well, printed) = repo.start(way, "--wip");
    let said = fs::read_to_string(repo.path("said")).unwrap_or_default();
    if !ended_well || said != SAID {
        return Err(format!("the shell wrote {said:?} and printed: {printed}"));
    }
    let line = printed
        .lines()
        .find_map(|line| line.find("git stash").map(|start| &line[start..]))
        .ok_or_else(|| format!("no line that brings the work back in: {printed}"))?;
    let restored = repo.command("sh").args(["-c", line]).output().unwrap();
    if !restored.status.success() {
        return Err(format!("{line}: {restored:?}"));
    }
    repo.work_is_there()
}

#[test]
#[ignore = "needs Nix and the network"]
fn each_way_opens_a_real_shell_and_keeps_unsaved_work() {
    let home = TempDir::new().unwrap();
    let mut wrong = Vec::new();
    for way in WAYS {
        let result = check(way, home.path());
        eprintln!("{}: {result:?}", way.name);
        if let Err(what) = result {
            wrong.push(format!("{}: {what}", way.name));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}
