//! A temporary current folder and environment for scope tests, put back on drop.
//! The environment is shared by the whole test process, so run with `--test-threads=1`.

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::{env, fs};
use tempfile::TempDir;

pub struct TestEnv {
    dir: TempDir,
    old_dir: Option<PathBuf>,
    old_vars: Vec<(&'static str, Option<OsString>)>,
}

impl TestEnv {
    /// Move to a fresh folder, then set (`Some`) or remove (`None`) each variable.
    pub fn new(vars: &[(&'static str, Option<&str>)]) -> Self {
        let mut test_env = Self {
            dir: TempDir::new().unwrap(),
            old_dir: env::current_dir().ok(),
            old_vars: Vec::new(),
        };
        env::set_current_dir(test_env.dir.path()).unwrap();
        for (name, value) in vars {
            test_env.set(name, *value);
        }
        test_env
    }

    pub fn set(&mut self, name: &'static str, value: Option<&str>) {
        self.old_vars.push((name, env::var_os(name)));
        match value {
            Some(value) => env::set_var(name, value),
            None => env::remove_var(name),
        }
    }

    /// Write a program that only records its arguments, one call per line.
    pub fn fake_program(&self, name: &str) -> PathBuf {
        let program = self.dir.path().join(name);
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\n",
            self.calls_file(name).display()
        );
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        program
    }

    /// Put the fresh folder first on `PATH`, so the fake programs are found first.
    pub fn use_fakes_on_path(&mut self) {
        let old = env::var("PATH").unwrap_or_default();
        let path = format!("{}:{}", self.dir.path().display(), old);
        self.set("PATH", Some(&path));
    }

    pub fn calls(&self, name: &str) -> String {
        fs::read_to_string(self.calls_file(name)).unwrap_or_default()
    }

    fn calls_file(&self, name: &str) -> PathBuf {
        self.dir.path().join(format!("{name}.calls"))
    }
}

impl Drop for TestEnv {
    fn drop(&mut self) {
        for (name, value) in self.old_vars.iter().rev() {
            match value {
                Some(value) => env::set_var(name, value),
                None => env::remove_var(name),
            }
        }
        if let Some(old_dir) = &self.old_dir {
            let _ = env::set_current_dir(old_dir);
        }
    }
}
