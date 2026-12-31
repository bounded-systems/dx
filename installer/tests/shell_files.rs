//! Runs the installer in a made-up home folder with a stand-in `nix`, and checks that the
//! shell files in it are never lost, whether the installation works, fails or is cut off.
//! No Nix and no Home Manager is started, and no real home folder is used.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

/// Home Manager would manage these. `.bashrc` is a link, as dotfile tools make it.
const FILES: [&str; 6] = [
    ".zshenv",
    ".zshrc",
    ".bashrc",
    ".bash_profile",
    ".profile",
    ".config/home-manager/nested/home.nix",
];

struct Home {
    dir: TempDir,
}

impl Home {
    fn new() -> Self {
        let home = Self {
            dir: TempDir::new().unwrap(),
        };
        for folder in ["dotfiles", ".config/home-manager/nested"] {
            fs::create_dir_all(home.path().join(folder)).unwrap();
        }
        fs::create_dir_all(home.dir.path().join("programs")).unwrap();
        fs::create_dir_all(home.dir.path().join("built")).unwrap();
        for file in FILES {
            if file == ".bashrc" {
                fs::write(home.path().join("dotfiles/bashrc"), text_of(file)).unwrap();
                symlink("dotfiles/bashrc", home.path().join(file)).unwrap();
            } else {
                fs::write(home.path().join(file), text_of(file)).unwrap();
            }
        }
        home
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn program(&self, name: &str, script: &str) {
        let program = self.dir.path().join(name);
        fs::write(&program, format!("#!/bin/sh\nset -e\n{script}\n")).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Let the build succeed, and run `script` as the activation it built. Like Home Manager,
    /// the activation stops if a shell file is still in its way, then links its own.
    fn activation(&self, script: &str) {
        let built = self.dir.path().join("built");
        self.program("programs/nix", &format!("echo '{}'", built.display()));
        self.program(
            "built/activate",
            &format!(
                "if [ -e \"$HOME/.zshrc\" ]; then echo in the way >&2; exit 1; fi\n\
                 ln -s /dev/null \"$HOME/.zshrc\"\n\
                 {script}"
            ),
        );
    }

    fn install(&self) -> Output {
        let path = std::env::var("PATH").unwrap();
        let programs = self.dir.path().join("programs");
        Command::new(env!("CARGO_BIN_EXE_dx-installer"))
            .current_dir(self.dir.path())
            .env("HOME", self.path())
            .env("USER", "someone")
            .env("HOSTNAME", "somewhere")
            .env("PATH", format!("{}:{path}", programs.display()))
            .output()
            .unwrap()
    }

    fn assert_files_in_place(&self, output: &Output) {
        for file in FILES {
            let text = fs::read_to_string(self.path().join(file)).unwrap_or_default();
            assert_eq!(text, text_of(file), "{file}: {output:?}");
        }
        assert!(is_link(&self.path().join(".bashrc")), "{output:?}");
    }

    /// Run the printed `mv` lines as a person would.
    fn follow_the_way_back(&self, printed: &str) {
        let lines: Vec<&str> = printed
            .lines()
            .filter(|line| line.starts_with("  mv "))
            .collect();
        assert!(!lines.is_empty(), "no way back in: {printed}");
        let status = Command::new("sh")
            .args(["-ec", &lines.join("\n")])
            .env("HOME", self.path())
            .status()
            .unwrap();
        assert!(status.success(), "{printed}");
    }
}

fn text_of(file: &str) -> String {
    format!("my own {file}\n")
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.file_type().is_symlink())
}

#[test]
fn a_failed_build_leaves_every_file_in_its_place() {
    let home = Home::new();
    home.program("programs/nix", "echo no such user >&2\nexit 1");

    let output = home.install();

    assert!(!output.status.success(), "{output:?}");
    home.assert_files_in_place(&output);
}

#[test]
fn a_build_without_an_activation_leaves_every_file_in_its_place() {
    let home = Home::new();
    home.program("programs/nix", "true");

    let output = home.install();

    assert!(!output.status.success(), "{output:?}");
    home.assert_files_in_place(&output);
}

#[test]
fn a_failed_activation_puts_every_file_back() {
    let home = Home::new();
    home.activation("exit 1");

    let output = home.install();

    assert!(!output.status.success(), "{output:?}");
    home.assert_files_in_place(&output);
}

#[test]
fn an_installation_cut_off_has_already_printed_the_way_back() {
    let home = Home::new();
    home.activation("kill -9 $PPID");

    let output = home.install();

    assert_eq!(output.status.code(), None, "{output:?}");
    home.follow_the_way_back(&String::from_utf8_lossy(&output.stdout));
    home.assert_files_in_place(&output);
}

#[test]
fn a_failure_after_the_activation_prints_the_way_back() {
    let home = Home::new();
    home.activation("true");

    let output = home.install();

    assert!(!output.status.success(), "{output:?}");
    assert!(is_link(&home.path().join(".zshrc")), "{output:?}");
    home.follow_the_way_back(&String::from_utf8_lossy(&output.stderr));
    home.assert_files_in_place(&output);
}

#[test]
fn an_installation_that_works_makes_room_for_the_new_files() {
    let home = Home::new();
    home.activation(
        "mkdir -p \"$HOME/.dx/bin\"\n\
         printf '#!/bin/sh\\n' > \"$HOME/.dx/bin/dx\"\n\
         chmod +x \"$HOME/.dx/bin/dx\"",
    );

    let output = home.install();

    assert!(output.status.success(), "{output:?}");
    assert!(is_link(&home.path().join(".zshrc")), "{output:?}");
    assert!(!home.path().join(".bashrc").exists(), "{output:?}");
}
