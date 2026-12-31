use crate::errors::{DxError, DxErrorCode, Result};
use serde_json::Value;
use std::collections::HashMap;
use std::env;
use std::process::{Command, Stdio};

/// Hardcoded paths to system commands for reliable execution outside devshell
mod sys_paths {
    use std::env;

    /// Path to nix command in Nix store
    pub const NIX: &str = "/nix/var/nix/profiles/default/bin/nix";
    /// Path to uname command (usually in system)
    pub const UNAME: &str = "/usr/bin/uname";

    /// Create a Command with the correct path
    pub fn cmd(name: &str) -> std::process::Command {
        let path = match name {
            "nix" => {
                // Prefer DX_NIX_PATH if set, fallback to hardcoded path
                env::var("DX_NIX_PATH").unwrap_or_else(|_| NIX.to_string())
            }
            "uname" => UNAME.to_string(),
            _ => name.to_string(), // fallback to original command name
        };
        std::process::Command::new(path)
    }
}

/// Nix command builder for consistent invocation
pub struct NixCmd {
    args: Vec<String>,
    interactive: bool,
    capture_output: bool,
    env_vars: HashMap<String, String>,
}

impl NixCmd {
    /// Create a new nix command with the given subcommand
    pub fn new(subcommand: &str) -> Self {
        let mut cmd = Self {
            args: vec!["nix".to_string(), subcommand.to_string()],
            interactive: false,
            capture_output: false,
            env_vars: HashMap::new(),
        };

        // Set quiet defaults - no progress bars unless verbose mode
        cmd.env_vars.insert(
            "NIX_CONFIG".to_string(),
            "experimental-features = nix-command flakes".to_string(),
        );

        cmd
    }

    /// Add an argument to the command
    pub fn arg<S: AsRef<str>>(mut self, arg: S) -> Self {
        self.args.push(arg.as_ref().to_string());
        self
    }

    /// Add multiple arguments
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for arg in args {
            self.args.push(arg.as_ref().to_string());
        }
        self
    }

    /// Enable impure mode
    pub fn impure(self) -> Self {
        self.arg("--impure")
    }

    /// Accept flake config
    pub fn accept_flake_config(self) -> Self {
        self.arg("--accept-flake-config")
    }

    /// Don't create result symlinks (for build commands)
    pub fn no_link(self) -> Self {
        self.arg("--no-link")
    }

    /// Print out paths (for build commands)
    pub fn print_out_paths(self) -> Self {
        self.arg("--print-out-paths")
    }

    /// Enable JSON output
    pub fn json(self) -> Self {
        self.arg("--json")
    }

    /// Don't write lock file
    pub fn no_write_lock_file(self) -> Self {
        self.arg("--no-write-lock-file")
    }

    /// Enable verbose output (shows progress)
    pub fn verbose(mut self) -> Self {
        // Remove quiet NIX_CONFIG and allow progress
        self.env_vars.remove("NIX_CONFIG");
        self.arg("-L")
    }

    /// Enable quiet mode
    pub fn quiet(self) -> Self {
        self.arg("--quiet")
    }

    /// Set this command as interactive (inherits stdio)
    pub fn interactive(mut self) -> Self {
        self.interactive = true;
        self
    }

    /// Capture output instead of streaming to stdout/stderr
    pub fn capture(mut self) -> Self {
        self.capture_output = true;
        self
    }

    /// Execute the command and return the result
    pub fn run(self) -> Result<NixOutput> {
        let mut cmd = sys_paths::cmd(&self.args[0]);
        cmd.args(&self.args[1..]);

        // Apply environment variables
        for (key, value) in &self.env_vars {
            cmd.env(key, value);
        }

        if self.interactive {
            // Interactive mode - inherit stdio and wait
            let status = cmd.status().map_err(|e| {
                DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Failed to execute nix: {}", e),
                )
            })?;

            Ok(NixOutput {
                success: status.success(),
                stdout: String::new(),
                stderr: String::new(),
                exit_code: status.code().unwrap_or(1),
            })
        } else if self.capture_output {
            // Capture mode - collect stdout/stderr
            let output = cmd.output().map_err(|e| {
                DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Failed to execute nix: {}", e),
                )
            })?;

            Ok(NixOutput {
                success: output.status.success(),
                stdout: String::from_utf8_lossy(&output.stdout).to_string(),
                stderr: String::from_utf8_lossy(&output.stderr).to_string(),
                exit_code: output.status.code().unwrap_or(1),
            })
        } else {
            // Streaming mode - show output but wait for completion
            cmd.stdout(Stdio::inherit());
            cmd.stderr(Stdio::inherit());

            let status = cmd.status().map_err(|e| {
                DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Failed to execute nix: {}", e),
                )
            })?;

            Ok(NixOutput {
                success: status.success(),
                stdout: String::new(),
                stderr: String::new(),
                exit_code: status.code().unwrap_or(1),
            })
        }
    }

    /// Execute the command, replacing the current process (Unix only)
    #[cfg(unix)]
    pub fn exec(self) -> Result<()> {
        use std::os::unix::process::CommandExt;

        let mut cmd = sys_paths::cmd(&self.args[0]);
        cmd.args(&self.args[1..]);

        // Apply environment variables
        for (key, value) in &self.env_vars {
            cmd.env(key, value);
        }

        let err = cmd.exec();
        Err(DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to exec nix: {}", err),
        ))
    }
}

/// Result of executing a nix command
pub struct NixOutput {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl NixOutput {
    /// Parse JSON from stdout
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_str(&self.stdout).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("Failed to parse JSON output: {}", e),
            )
        })
    }

    /// Get stdout as lines
    pub fn lines(&self) -> Vec<&str> {
        self.stdout.lines().collect()
    }

    /// Ensure the command succeeded
    pub fn check(self) -> Result<Self> {
        if self.success {
            Ok(self)
        } else {
            Err(DxError::new(
                DxErrorCode::DXE1001,
                format!("Nix command failed: {}", self.stderr),
            ))
        }
    }
}

/// Utilities for common Nix operations
pub struct NixUtil;

/// Configuration for Nix commands
#[derive(Default)]
pub struct NixCmdConfig {
    /// Whether to allow lock file writes
    pub allow_lock_writes: bool,
    /// Whether to run in quiet mode
    pub quiet: bool,
}

impl NixCmd {
    /// Create a new NixCmd with the given configuration
    pub fn with_config(config: NixCmdConfig) -> Self {
        let mut cmd = Self::new("develop");
        if !config.allow_lock_writes {
            cmd = cmd.no_write_lock_file();
        }
        if config.quiet {
            cmd = cmd.quiet();
        }
        cmd
    }
}

impl NixUtil {
    /// Detect the current Nix system
    pub fn current_system() -> Result<String> {
        // Fallback to environment variable
        if let Ok(system) = env::var("NIX_SYSTEM") {
            return Ok(system);
        }

        // Use uname to detect system directly (most reliable)
        let arch_output = sys_paths::cmd("uname").arg("-m").output().map_err(|e| {
            DxError::new(DxErrorCode::DXE1001, format!("Failed to run uname: {}", e))
        })?;

        let arch = String::from_utf8_lossy(&arch_output.stdout)
            .trim()
            .to_string();

        let os_output = sys_paths::cmd("uname").arg("-s").output().map_err(|e| {
            DxError::new(DxErrorCode::DXE1001, format!("Failed to run uname: {}", e))
        })?;

        let os = String::from_utf8_lossy(&os_output.stdout)
            .trim()
            .to_string();

        let system = match (arch.as_str(), os.as_str()) {
            ("x86_64", "Linux") => "x86_64-linux",
            ("aarch64", "Linux") | ("arm64", "Linux") => "aarch64-linux",
            ("x86_64", "Darwin") => "x86_64-darwin",
            ("aarch64", "Darwin") | ("arm64", "Darwin") => "aarch64-darwin",
            _ => {
                return Err(DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Unsupported system: {}-{}", arch, os),
                ))
            }
        };

        Ok(system.to_string())
    }

    /// List available devShells in a flake
    pub fn list_devshells(flake_ref: &str) -> Result<Vec<String>> {
        let system = Self::current_system()?;
        let attr = format!("{}#devShells.{}", flake_ref, system);

        let output = NixCmd::new("eval")
            .arg("--json")
            .arg("--apply")
            .arg("builtins.attrNames")
            .arg(&attr)
            .capture()
            .run()?;

        if output.success {
            let names: Vec<String> = output.json()?;
            Ok(names)
        } else {
            // Fallback to empty list if devShells doesn't exist
            Ok(vec![])
        }
    }

    /// List available apps in a flake
    pub fn list_apps(flake_ref: &str) -> Result<Vec<String>> {
        let attr = format!("{}#apps", flake_ref);

        let output = NixCmd::new("eval")
            .arg("--json")
            .arg("--apply")
            .arg("builtins.attrNames")
            .arg(&attr)
            .capture()
            .run()?;

        if output.success {
            let names: Vec<String> = output.json()?;
            Ok(names)
        } else {
            Ok(vec![])
        }
    }

    /// List available packages for current system in a flake
    pub fn list_packages(flake_ref: &str) -> Result<Vec<String>> {
        let system = Self::current_system()?;
        let attr = format!("{}#packages.{}", flake_ref, system);

        let output = NixCmd::new("eval")
            .arg("--json")
            .arg("--apply")
            .arg("builtins.attrNames")
            .arg(&attr)
            .capture()
            .run()?;

        if output.success {
            let names: Vec<String> = output.json()?;
            Ok(names)
        } else {
            Ok(vec![])
        }
    }

    /// Get flake metadata
    pub fn flake_metadata(flake_ref: &str) -> Result<Value> {
        let output = NixCmd::new("flake")
            .arg("metadata")
            .json()
            .no_write_lock_file()
            .arg(flake_ref)
            .capture()
            .run()?
            .check()?;

        output.json()
    }

    /// Build a flake attribute and return store paths
    pub fn build_attr(attr: &str, no_link: bool, print_paths: bool) -> Result<Vec<String>> {
        let mut cmd = NixCmd::new("build").arg(attr);

        if no_link {
            cmd = cmd.no_link();
        }
        if print_paths {
            cmd = cmd.print_out_paths();
        }

        let output = cmd.capture().run()?.check()?;

        Ok(output.lines().iter().map(|s| s.to_string()).collect())
    }

    /// The Nix command that opens a development shell
    fn interactive_command(attr: &str, impure: bool, accept_flake_config: bool) -> NixCmd {
        let mut cmd = NixCmd::new("develop")
            .arg(attr)
            .no_write_lock_file()
            .accept_flake_config()
            .interactive();

        if impure {
            cmd = cmd.impure();
        }
        if accept_flake_config {
            cmd = cmd.accept_flake_config();
        }

        // Forward terminal and Warp-related environment variables for auto-warpify
        cmd.args([
            "--keep",
            "TERM_PROGRAM",
            "--keep",
            "WARP_SESSION_ID",
            "--keep",
            "WARP_IS_LOCAL_SHELL_SESSION",
            "--keep",
            "TERM_PROGRAM_VERSION",
        ])
    }

    /// Enter a development shell interactively
    pub fn develop_interactive(attr: &str, impure: bool, accept_flake_config: bool) -> Result<()> {
        let cmd = Self::interactive_command(attr, impure, accept_flake_config);

        #[cfg(unix)]
        {
            cmd.exec()
        }

        #[cfg(not(unix))]
        {
            let output = cmd.run()?;
            if !output.success {
                return Err(DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Development shell failed: {}", output.stderr),
                ));
            }
            Ok(())
        }
    }

    /// Run a command in a development shell
    pub fn develop_command(
        attr: &str,
        command_args: &[String],
        impure: bool,
        accept_flake_config: bool,
    ) -> Result<i32> {
        let mut cmd = NixCmd::new("develop")
            .arg(attr)
            .no_write_lock_file()
            .accept_flake_config();

        if impure {
            cmd = cmd.impure();
        }
        if accept_flake_config {
            cmd = cmd.accept_flake_config();
        }

        // Last, because Nix gives every word after -c to the command. The terminal and Warp
        // variables need no option: without --ignore-environment Nix passes them all on.
        cmd = cmd.arg("-c").args(command_args);

        let output = cmd.run()?;
        Ok(output.exit_code)
    }

    /// Run a flake app or package
    pub fn run_flake(attr: &str, args: &[String]) -> Result<i32> {
        let mut cmd = NixCmd::new("run").arg(attr);

        if !args.is_empty() {
            cmd = cmd.arg("--").args(args);
        }

        let output = cmd.run()?;
        Ok(output.exit_code)
    }

    /// Run a flake app or package (alias for run_flake)
    pub fn run(attr: &str, args: &[String]) -> Result<()> {
        let exit_code = Self::run_flake(attr, args)?;
        if exit_code != 0 {
            return Err(DxError::new(
                DxErrorCode::DXE1001,
                format!("Command failed with exit code {}", exit_code),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_gets_no_words_that_are_not_its_own() {
        let mut test_env = crate::scopes::test_env::TestEnv::new(&[]);
        let nix = test_env.fake_program("nix");
        test_env.set("DX_NIX_PATH", nix.to_str());

        let command = ["echo".to_string(), "hello".to_string()];
        NixUtil::develop_command(".#pure", &command, true, false).unwrap();

        let calls = test_env.calls("nix");
        let (options, words) = calls.trim_end().split_once(" -c ").unwrap();
        assert_eq!(words, "echo hello", "{calls}");
        assert!(options.contains("--impure"), "{calls}");
        // Nix refuses --keep unless --ignore-environment is given too
        assert!(!options.contains("--keep"), "{calls}");
    }

    #[test]
    fn an_open_shell_gets_only_options_nix_takes() {
        // Read, not run: opening a shell replaces the test process
        let cmd = NixUtil::interactive_command(".#pure", true, false);

        let options = [
            "nix",
            "develop",
            ".#pure",
            "--no-write-lock-file",
            "--accept-flake-config",
            "--impure",
        ];
        assert_eq!(cmd.args, options);
    }
}
