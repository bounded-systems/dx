use crate::errors::{DxError, Result};
use clap::Args;
use std::io::IsTerminal;

/// Shell scope: development shell management
/// Covers devShells, Nix environments, purity validation, tool routing
///
/// Environment Variables:
/// - DX_DEV_SHELL_ACTIVE=1  Indicates active devshell (managed internally)
/// - DX_SWITCH=1            Internal marker for shell switching process
/// - DX_ALLOW_NESTED=1      Enable explicit shell nesting (user opt-in)
/// - DX_DISABLE_AUTOSWITCH=1 Disable automatic shell switching (user opt-out)
///
/// The default behavior is to auto-switch when entering an interactive shell
/// while already in a devshell. This avoids accidentally deep nesting of shells.
/// Set DX_DISABLE_AUTOSWITCH=1 to prevent auto-switching and get a warning instead.
/// Set DX_ALLOW_NESTED=1 to explicitly allow shell nesting.
#[derive(Args, Debug)]
pub struct Check {
    /// Output in JSON format
    #[arg(long)]
    pub json: bool,

    /// Ensure pure devshell invariants (strictDeps, PATH, pins)
    #[arg(long)]
    pub pure: bool,

    /// Print the resolved tool map
    #[arg(long)]
    pub tools: bool,

    /// Shell profile to check
    #[arg(long)]
    pub profile: Option<String>,

    /// Check for Nix store path leakage
    #[arg(long)]
    pub check_store_paths: bool,
}

#[derive(Args, Debug)]
pub struct Build {
    /// devShell flake attribute (e.g., .#pure or .#impure)
    #[arg(long, default_value = ".#pure")]
    pub attr: String,

    /// Use flake.lock as-is (don't update)
    #[arg(long)]
    pub locked: bool,

    /// Update flake inputs before building
    #[arg(long, conflicts_with = "locked")]
    pub update: bool,

    /// Build shell closure for offline use
    #[arg(long)]
    pub closure: bool,

    /// Shell profile name to build
    pub profile: Option<String>,
}

#[derive(Args, Debug)]
pub struct Run {
    /// devShell attribute to enter
    #[arg(long, default_value = ".#pure")]
    pub attr: String,

    /// Use pure shell (no host environment)
    #[arg(long)]
    pub pure: bool,

    /// Use impure shell (default)
    #[arg(long, conflicts_with = "pure")]
    pub impure: bool,

    /// Shell profile to enter
    #[arg(long)]
    pub profile: Option<String>,

    /// Switch to new devshell (replace current shell instead of nesting)
    #[arg(long)]
    pub switch: bool,

    /// Enable Warp integration. Auto-applies when TERM_PROGRAM=WarpTerminal. Use DX_DISABLE_WARPIFY_AUTO=1 to disable auto-detection.
    #[arg(long)]
    pub warpify: bool,

    /// Stash uncommitted work before shell entry and print the line that brings it back. Without this flag, dx refuses to start while work is uncommitted.
    #[arg(long)]
    pub wip: bool,

    /// Command to run in the shell after entering (pass after `--`)
    #[arg(last = true)]
    pub args: Vec<String>,
}

impl Check {
    pub fn exec(self) -> Result<()> {
        eprintln!("🐚 Checking shell environment...");

        if self.json {
            return self.check_json();
        }

        // Human-readable checks
        self.check_human()
    }

    fn check_json(&self) -> Result<()> {
        // TODO: Implement JSON shell checks
        eprintln!("📊 JSON shell check not yet implemented");
        Ok(())
    }

    fn check_human(&self) -> Result<()> {
        eprintln!("📋 Running shell environment checks...");

        if let Some(profile) = &self.profile {
            eprintln!("🎯 Checking profile: {}", profile);
        }

        // Check devshell detection
        let in_devshell = crate::envctl::detect_devshell();
        eprintln!(
            "🔍 Currently in devshell: {}",
            if in_devshell { "yes" } else { "no" }
        );

        if self.pure {
            eprintln!("🧹 Checking shell purity...");
            self.check_purity()?;
        }

        if self.tools {
            eprintln!("🔧 Tool resolution map:");
            self.show_tool_map()?;
        }

        if self.check_store_paths {
            eprintln!("📦 Checking for Nix store path leakage...");
            self.check_store_path_leakage()?;
        }

        eprintln!("✅ Shell environment check complete");
        Ok(())
    }

    fn check_purity(&self) -> Result<()> {
        // TODO: Check shell purity invariants
        eprintln!("   Purity check not yet implemented");
        Ok(())
    }

    fn show_tool_map(&self) -> Result<()> {
        // Show resolved tool paths via dx router
        crate::router::RouterManager::handle_index_status()
    }

    fn check_store_path_leakage(&self) -> Result<()> {
        // TODO: Check for unwanted Nix store paths in environment
        eprintln!("   Store path leakage check not yet implemented");
        Ok(())
    }
}

impl Build {
    pub fn exec(self) -> Result<()> {
        eprintln!("🔨 Building shell environment...");

        if self.update && !self.locked {
            eprintln!("📦 Updating flake inputs...");
            // TODO: Implement flake update
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                "Flake update not yet implemented",
            ));
        }

        // Get current system
        let system = crate::nix::NixUtil::current_system()?;

        let attr = if let Some(profile) = &self.profile {
            format!(".#devShells.{}.{}", system, profile)
        } else {
            // For non-profile, check if attr is a simple shell name or full path
            if self.attr.starts_with(".#") {
                self.attr.clone()
            } else {
                format!(".#devShells.{}.{}", system, self.attr)
            }
        };

        eprintln!("🚀 Building shell: {}", attr);

        if self.closure {
            self.build_closure(&attr)
        } else {
            self.build_shell(&attr)
        }
    }

    fn build_shell(&self, attr: &str) -> Result<()> {
        eprintln!("   Building shell attribute: {}", attr);

        let paths = crate::nix::NixUtil::build_attr(attr, !self.locked, true)?;

        if paths.is_empty() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                "No store paths returned from nix build",
            ));
        }

        for path in &paths {
            println!("{}", path);
        }

        eprintln!("✅ Built shell: {} store paths", paths.len());
        Ok(())
    }

    fn build_closure(&self, attr: &str) -> Result<()> {
        eprintln!("   Building shell closure for offline use: {}", attr);
        // TODO: Execute `nix build --out-link shell-closure {attr}`
        eprintln!("   Shell closure build not yet implemented");
        Ok(())
    }
}

impl Run {
    pub fn exec(self) -> Result<()> {
        let shell_type = if self.pure { "pure" } else { "impure" };
        eprintln!("🐚 Entering {} development shell...", shell_type);

        // Get current system
        let system = crate::nix::NixUtil::current_system()?;

        let attr = if let Some(profile) = &self.profile {
            format!(".#devShells.{}.{}", system, profile)
        } else if self.pure {
            format!(".#devShells.{}.pure", system)
        } else {
            // For non-pure/non-profile, check if attr is a simple shell name or full path
            if self.attr.starts_with(".#") {
                self.attr.clone()
            } else {
                format!(".#devShells.{}.{}", system, self.attr)
            }
        };

        if let Some(profile) = &self.profile {
            eprintln!("📋 Using profile: {}", profile);
        }

        let interactive = self.args.is_empty();

        // Early exit if nesting is explicitly allowed
        if std::env::var("DX_ALLOW_NESTED")
            .map(|v| v == "1")
            .unwrap_or(false)
        {
            eprintln!("[dx:debug] Nested shells explicitly allowed via DX_ALLOW_NESTED=1");
            return self.exec_shell(&attr, interactive, resolve_warpify(self.warpify));
        }

        // Handle shell switching logic. A switch opens a shell, so a given command never switches.
        if interactive && crate::envctl::detect_devshell() {
            // Check if spawned by nix shell by env var heuristic
            let is_nix_subshell = std::env::var("IN_NIX_SHELL").is_ok();

            eprintln!(
                "[dx:debug] Parent process detection: is_nix_subshell={}",
                is_nix_subshell
            );

            if self.switch
                || (is_nix_subshell
                    && !std::env::var("DX_DISABLE_AUTOSWITCH")
                        .map(|v| v == "1")
                        .unwrap_or(false))
            {
                // Explicit switch requested or auto-switch for nix subshells
                let mode = if self.switch { "explicit" } else { "auto" };
                eprintln!("🔄 Switching devshell ({})", mode);
                std::env::set_var("DX_SWITCH", "1");
                return self.exec_switch(&attr);
            } else {
                // Auto-switch disabled - show hint. No shell opens, so unsaved work stays as it is.
                eprintln!("[dx] Already in devshell. Use --switch to replace current shell.");
                return Ok(());
            }
        }

        // Auto-resolve warpify based on CLI flag and environment
        let apply_warpify = resolve_warpify(self.warpify);

        self.exec_shell(&attr, interactive, apply_warpify)
    }

    fn exec_shell(&self, attr: &str, interactive: bool, apply_warpify: bool) -> Result<()> {
        self.handle_unsaved_work()?;

        if interactive {
            // Interactive shell
            if apply_warpify {
                self.enter_interactive_shell_warpify(attr)
            } else {
                self.enter_interactive_shell(attr)
            }
        } else {
            // Execute command in shell
            eprintln!("🚀 Running command in shell: {:?}", self.args);
            if apply_warpify {
                self.run_command_in_shell_warpify(attr)
            } else {
                self.run_command_in_shell(attr)
            }
        }
    }

    fn enter_interactive_shell(&self, attr: &str) -> Result<()> {
        eprintln!("   Entering interactive shell: {}", attr);

        crate::nix::NixUtil::develop_interactive(
            attr,
            self.impure,
            false, // TODO: add accept_flake_config flag
        )
    }

    fn run_command_in_shell(&self, attr: &str) -> Result<()> {
        eprintln!("   Running in shell {}: {:?}", attr, self.args);

        let exit_code = crate::nix::NixUtil::develop_command(
            attr,
            &self.args,
            self.impure,
            false, // TODO: add accept_flake_config flag
        )?;

        if exit_code != 0 {
            std::process::exit(exit_code);
        }

        Ok(())
    }

    /// Enter interactive shell with Warp auto-warpify hook (no dotfile changes)
    /// This emits the original auto-warpify hook that would have been added to ~/.bashrc:
    /// echo -e '\n# Auto-Warpify\n[[ "$-" == *i* ]] && printf '\''P$f{"hook": "SourcedRcFileForWarp", "value": { "shell": "bash", "uname": "'$(uname)'" }}\x9c'\' ' >> ~/.bashrc
    /// But instead of modifying dotfiles, we emit it once at shell entry as a runtime hook.
    fn enter_interactive_shell_warpify(&self, attr: &str) -> Result<()> {
        eprintln!("   Entering interactive shell with Warp hook: {}", attr);

        let warpify_cmd = warpify_wrapper_snippet();
        let wrapper_script = format!(
            "export DX_WARPIFY=1; export DX_WARPIFY_FORMAT=DCS; export DX_SHELL_QUIET=1; {warpify_cmd}; exec \"$SHELL\" -l"
        );

        let exit_code = crate::nix::NixUtil::develop_command(
            attr,
            &["sh".to_string(), "-c".to_string(), wrapper_script],
            self.impure,
            false,
        )?;

        if exit_code != 0 {
            std::process::exit(exit_code);
        }

        Ok(())
    }

    /// Run command in shell with Warp auto-warpify hook (no dotfile changes)
    fn run_command_in_shell_warpify(&self, attr: &str) -> Result<()> {
        eprintln!(
            "   Running in shell with Warp hook {}: {:?}",
            attr, self.args
        );

        let warpify_cmd = warpify_wrapper_snippet();
        let escaped_cmd = sh_escape_args(&self.args);
        let wrapper_script = format!(
            "export DX_WARPIFY=1; export DX_WARPIFY_FORMAT=DCS; export DX_SHELL_QUIET=1; {warpify_cmd}; exec {escaped_cmd}"
        );

        let exit_code = crate::nix::NixUtil::develop_command(
            attr,
            &["sh".to_string(), "-c".to_string(), wrapper_script],
            self.impure,
            false,
        )?;

        if exit_code != 0 {
            std::process::exit(exit_code);
        }

        Ok(())
    }

    /// Refuse to start while work is uncommitted (DX contract requirement).
    /// With `--wip`, stash the work instead, with a timestamp-based message for easy
    /// identification, and print the line that brings it back. Called only where a shell
    /// really opens, so that no work is stashed for nothing.
    fn handle_unsaved_work(&self) -> Result<()> {
        // Check if we're in a git repository
        if !self.is_git_repo()? {
            return Ok(());
        }

        // Check if there are uncommitted changes (staged, unstaged or untracked)
        let status = self.git_status()?;
        if status.is_empty() {
            return Ok(());
        }

        if !self.wip {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                unsaved_work_message(&status),
            ));
        }

        eprintln!("⚠️  Uncommitted git changes detected");
        eprintln!("📦 Auto-stashing changes before shell entry (DX contract requirement)...");

        // Create a timestamped stash
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let stash_msg = format!("dx-auto-stash-{}-{}", timestamp, std::process::id());

        // Stash both staged and unstaged changes
        let stash_id = Self::git_stash(&stash_msg, &[])?;

        eprintln!("✅ Changes stashed as: {}", stash_msg);
        eprintln!("💡 To bring them back: {}", restore_line(&stash_id));

        Ok(())
    }

    /// Check if the current directory is a git repository
    fn is_git_repo(&self) -> Result<bool> {
        let output = std::process::Command::new("git")
            .args(["rev-parse", "--is-inside-work-tree"])
            .output();

        match output {
            Ok(output) => Ok(output.status.success()),
            Err(_) => Ok(false), // git not available or not a repo
        }
    }

    /// The uncommitted changes, one `git status --porcelain` line each; empty when there are none
    fn git_status(&self) -> Result<String> {
        let output = std::process::Command::new("git")
            .args(["status", "--porcelain"])
            .output()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1010,
                    format!("Failed tocheck git status: {}", e),
                )
            })?;

        if !output.status.success() {
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                "Git status check failed",
            ));
        }

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// The Nix command a switch becomes: the devshell, with `shell` as a login shell in it.
    fn switch_command(&self, attr: &str, shell: &str) -> std::process::Command {
        let mut cmd = std::process::Command::new("nix");
        cmd.args([
            "develop",
            attr,
            "--no-write-lock-file",
            "--accept-flake-config",
        ]);

        // Apply purity choice consistently
        if !self.pure || self.impure {
            cmd.arg("--impure");
        }

        // Replace current process with an interactive login shell. Nix starts the first word
        // after -c itself, so the program and its option are separate words.
        cmd.args(["-c", shell, "-l"]);
        cmd
    }

    /// Switch to a new shell by replacing the current process
    /// Uses execve on Unix platforms to avoid incrementing shell depth.
    /// On Windows (non-unix), falls back to spawn + wait + exit.
    fn exec_switch(&self, attr: &str) -> Result<()> {
        use std::os::unix::process::CommandExt;

        self.handle_unsaved_work()?;

        // Get user's preferred shell from environment
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());

        // Build nix develop command that will replace the current process
        let mut cmd = self.switch_command(attr, &shell);

        // Mark this as an intentional switch to avoid recursion
        cmd.env("DX_SWITCH", "1");

        // When switching, we explicitly don't want nesting
        cmd.env_remove("DX_ALLOW_NESTED");

        // Ensure all stdio is inherited
        cmd.stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit());

        // Execute the replace
        #[cfg(unix)]
        {
            // On Unix, use execve to replace the current process
            let err = cmd.exec();
            // Only reached on error
            Err(DxError::new(
                crate::errors::DxErrorCode::DXE1001,
                format!("Failed to replace current shell: {:?}", err),
            ))
        }

        #[cfg(not(unix))]
        {
            // On non-Unix platforms, fall back to spawn + wait + exit
            let status = cmd.spawn()?.wait()?;
            std::process::exit(status.code().unwrap_or(1));
        }
    }

    /// Create a git stash with the given message and return its commit id. The message must be
    /// a new one: it is how the new stash is told from an older one.
    pub(crate) fn git_stash(message: &str, options: &[&str]) -> Result<String> {
        let output = std::process::Command::new("git")
            .args(["stash", "push", "-u"])
            .args(options)
            .args(["-m", message])
            .output()
            .map_err(|e| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1010,
                    format!("Failed tocreate git stash: {}", e),
                )
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(DxError::new(
                crate::errors::DxErrorCode::DXE1010,
                format!("Git stash failed: {}", stderr),
            ));
        }

        // Git also succeeds when it found nothing it can stash, so look for the new stash. It
        // need not be the newest: another worktree may have added one to the same list since.
        let stashes = std::process::Command::new("git")
            .args(["stash", "list", "--format=%H %gs"])
            .output()?;
        String::from_utf8_lossy(&stashes.stdout)
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find(|(_, title)| title.ends_with(message))
            .map(|(id, _)| id.to_string())
            .ok_or_else(|| {
                DxError::new(
                    crate::errors::DxErrorCode::DXE1010,
                    "Git did not stash the uncommitted changes. Commit them, then run this again.",
                )
            })
    }
}

/// The line that brings one stash back, staged files staged again. It names the stash by its
/// id, so it is right even after newer stashes, and it leaves a copy in the stash list.
pub(crate) fn restore_line(stash_id: &str) -> String {
    format!("git stash apply --index {stash_id}")
}

/// Say what is not committed and what to do, from `git status --porcelain` lines
fn unsaved_work_message(status: &str) -> String {
    const SHOWN: usize = 20;
    let mut message =
        "dx run shell did not start: this folder has work that is not committed.\n".to_string();
    for line in status.lines().take(SHOWN) {
        let (code, file) = line.split_at_checked(3).unwrap_or((line, ""));
        let kind = match code.as_bytes() {
            [b'?', ..] => "new",
            [b' ', ..] => "changed",
            [_, b' ', ..] => "staged",
            _ => "staged and changed",
        };
        message.push_str(&format!("  {kind}: {file}\n"));
    }
    let more = status.lines().count().saturating_sub(SHOWN);
    if more > 0 {
        message.push_str(&format!("  and {more} more\n"));
    }
    message.push_str(
        "Nothing was changed. There are two ways forward:\n  \
         1. Commit the work, then run this again: git add -A && git commit -m 'WIP'\n  \
         2. Run this again with --wip. dx moves the work into a git stash, so the shell does \
         not see it, and prints the line that brings it back.",
    );
    message
}

/// Create a POSIX sh wrapper that detects the target shell at runtime
/// and emits the Warp auto-warpify DCS sequence. This is a runtime hook that
/// does NOT write to dotfiles - used by dx run shell --warpify.
///
/// Platform detection is compile-time embedded (PATH-independent) via crate::platform.
fn warpify_wrapper_snippet() -> String {
    let uname = crate::platform::uname();
    // TTY guard: only emit control sequences when stdout is a terminal
    // Runtime shell detection: use $SHELL basename, fallback to bash
    // Platform detection: compile-time embedded (no subprocess calls)
    // DCS format: \eP$f{"hook":"SourcedRcFileForWarp","value":{"shell":"<shell>","uname":"<uname>"}}\\
    let printf_body = format!(
        r#"printf '\eP$f{{"hook":"SourcedRcFileForWarp","value":{{"shell":"'"$_dx_shell"'","uname":"{uname}"}}}}\x9c'"#
    );
    format!(
        "if [ -t 1 ]; then _dx_shell=\"${{SHELL##*/}}\"; case \"$_dx_shell\" in bash|zsh|fish) ;; *) _dx_shell=bash;; esac; {}; fi",
        printf_body
    )
}

/// Escape shell arguments for safe passing through sh -c
/// Uses POSIX single-quote escaping: 'arg' becomes '\'arg\'' for embedded quotes
fn sh_escape_args(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            // Replace each single quote with '"'"' (end quote, escaped quote, start quote)
            let escaped = arg.replace('\'', r#"'"'"'"#);
            format!("'{}'", escaped)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Check if we're running in Warp terminal
fn is_warp_terminal() -> bool {
    matches!(std::env::var("TERM_PROGRAM").as_deref(), Ok("WarpTerminal"))
}

/// Check if auto-warpify is disabled via environment variables
fn warpify_auto_disabled() -> bool {
    std::env::var_os("DX_DISABLE_WARPIFY_AUTO").is_some()
        || std::env::var_os("DX_NO_WARPIFY").is_some()
}

/// Check if warpify is forced via environment variable
fn warpify_forced() -> bool {
    std::env::var_os("DX_FORCE_WARPIFY").is_some()
}

/// Decide warpify from the force and auto-disable flags; force wins when both are set
fn warpify_override(force: bool, disable_auto: bool) -> Option<bool> {
    if force {
        Some(true)
    } else if disable_auto {
        Some(false)
    } else {
        None
    }
}

/// Check if we're currently in a devshell
fn in_devshell() -> bool {
    crate::envctl::detect_devshell()
}

/// Check if auto-switch is disabled
fn autoswitch_disabled() -> bool {
    std::env::var_os("DX_DISABLE_AUTOSWITCH").is_some()
}

/// Check if nested shells are allowed
fn allow_nested() -> bool {
    std::env::var_os("DX_ALLOW_NESTED").is_some()
}

/// Resolve whether to apply warpify based on CLI flag and environment
fn resolve_warpify(explicit_flag: bool) -> bool {
    // Debug logging if DX_WARPIFY_DEBUG is set
    let debug = std::env::var_os("DX_WARPIFY_DEBUG").is_some();
    let is_tty = std::io::stdout().is_terminal();

    if debug {
        eprintln!("[DEBUG] resolve_warpify: explicit_flag={}", explicit_flag);
        eprintln!("[DEBUG] is_tty={}", is_tty);
        eprintln!("[DEBUG] TERM_PROGRAM={:?}", std::env::var("TERM_PROGRAM"));
        eprintln!(
            "[DEBUG] WARP_SESSION_ID={:?}",
            std::env::var("WARP_SESSION_ID").map(|s| s.len())
        );
        eprintln!("[DEBUG] DX_WARPIFY={:?}", std::env::var("DX_WARPIFY"));
        eprintln!("[DEBUG] warpify_auto_disabled={}", warpify_auto_disabled());
        eprintln!("[DEBUG] warpify_forced={}", warpify_forced());
        eprintln!("[DEBUG] is_warp_terminal={}", is_warp_terminal());
    }

    // 1. Honor explicit flags first
    if explicit_flag {
        if debug {
            eprintln!("[DEBUG] resolve_warpify: true (explicit --warpify flag)");
        }
        return true;
    }

    // 2. Return false if not a TTY (no point warpifying non-interactive)
    if !is_tty {
        if debug {
            eprintln!("[DEBUG] resolve_warpify: false (not a TTY)");
        }
        return false;
    }

    // 3. Check for force and auto-disable flags
    if let Some(apply) = warpify_override(warpify_forced(), warpify_auto_disabled()) {
        if debug {
            let reason = if apply {
                "DX_FORCE_WARPIFY"
            } else {
                "auto disabled"
            };
            eprintln!("[DEBUG] resolve_warpify: {apply} ({reason})");
        }
        return apply;
    }

    // 4. Check for internal override
    if std::env::var("DX_WARPIFY").as_deref() == Ok("1") {
        if debug {
            eprintln!("[DEBUG] resolve_warpify: true (DX_WARPIFY=1)");
        }
        return true;
    }

    // 5. Primary detection: TERM_PROGRAM=WarpTerminal
    if is_warp_terminal() {
        if debug {
            eprintln!("[DEBUG] resolve_warpify: true (TERM_PROGRAM=WarpTerminal)");
        }
        return true;
    }

    // 6. Fallback: WARP_SESSION_ID exists
    if std::env::var_os("WARP_SESSION_ID").is_some() {
        if debug {
            eprintln!("[DEBUG] resolve_warpify: true (WARP_SESSION_ID present)");
        }
        return true;
    }

    // 7. No warpify conditions met
    if debug {
        eprintln!("[DEBUG] resolve_warpify: false (no conditions met)");
    }
    false
}

/// Test helper for warpify resolution with explicit environment state
#[cfg(test)]
fn resolve_warpify_with_env(
    explicit_flag: bool,
    term_program: Option<&str>,
    force: bool,
    disable_auto: bool,
) -> bool {
    if explicit_flag {
        return true;
    }
    let in_warp = matches!(term_program, Some("WarpTerminal"));
    warpify_override(force, disable_auto).unwrap_or(in_warp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sh_escape_args_basic() {
        let args = vec!["echo".to_string(), "hello".to_string()];
        let result = sh_escape_args(&args);
        assert_eq!(result, "'echo' 'hello'");
    }

    #[test]
    fn test_sh_escape_args_with_spaces() {
        let args = vec!["echo".to_string(), "hello world".to_string()];
        let result = sh_escape_args(&args);
        assert_eq!(result, "'echo' 'hello world'");
    }

    #[test]
    fn test_sh_escape_args_with_quotes() {
        let args = vec!["echo".to_string(), "say 'hello'".to_string()];
        let result = sh_escape_args(&args);
        assert_eq!(result, "'echo' 'say '\"'\"'hello'\"'\"''");
    }

    #[test]
    fn test_sh_escape_args_complex() {
        let args = vec![
            "bash".to_string(),
            "-c".to_string(),
            "echo \"it's working\"".to_string(),
        ];
        let result = sh_escape_args(&args);
        assert_eq!(result, "'bash' '-c' 'echo \"it'\"'\"'s working\"'");
    }

    #[test]
    fn a_switch_names_the_shell_as_a_program() {
        #[derive(clap::Parser)]
        struct Line {
            #[command(flatten)]
            run: Run,
        }
        let line = <Line as clap::Parser>::parse_from(["shell", "--switch"]);
        let cmd = line.run.switch_command(".#default", "/bin/zsh");
        let words: Vec<_> = cmd.get_args().map(|word| word.to_str().unwrap()).collect();

        // Nix starts the first word after -c itself; no shell reads the line
        let command = words.iter().position(|word| *word == "-c").unwrap();
        assert_eq!(words[command..], ["-c", "/bin/zsh", "-l"], "{words:?}");
    }

    #[test]
    fn test_warpify_wrapper_contains_required_tokens() {
        let wrapper = warpify_wrapper_snippet();

        // Should contain the TTY guard
        assert!(wrapper.contains("[ -t 1 ]"));

        // Should contain shell detection
        assert!(wrapper.contains("${SHELL##*/}"));

        // Should contain the SourcedRcFileForWarp hook
        assert!(wrapper.contains("SourcedRcFileForWarp"));

        // Should contain DCS delimiters
        assert!(wrapper.contains("\\eP$f"));
        assert!(wrapper.contains("\\x9c"));

        // Should have shell fallback
        assert!(wrapper.contains("bash|zsh|fish"));
        assert!(wrapper.contains("_dx_shell=bash"));
    }

    #[test]
    fn test_warpify_wrapper_single_printf() {
        let wrapper = warpify_wrapper_snippet();

        // Should contain exactly one printf call
        let printf_count = wrapper.matches("printf").count();
        assert_eq!(printf_count, 1, "Should have exactly one printf call");
    }

    #[test]
    fn warpify_snippet_has_no_runtime_uname() {
        let s = warpify_wrapper_snippet();
        // Should NOT contain runtime uname subprocess calls
        assert!(!s.contains("$(uname)"));
        assert!(!s.contains("`uname`"));
        // Should include the embedded platform string
        assert!(s.contains(crate::platform::uname()));
    }

    #[test]
    fn platform_detection_is_compile_time() {
        // Verify platform module provides expected constants
        let platform = crate::platform::uname();
        assert!(!platform.is_empty());

        // Verify platform helpers are consistent with the main function
        let snippet = warpify_wrapper_snippet();
        assert!(snippet.contains(platform));
    }

    #[test]
    fn a_command_runs_inside_a_nix_shell_instead_of_a_new_shell() {
        #[derive(clap::Parser)]
        struct Line {
            #[command(flatten)]
            run: Run,
        }
        for options in [vec!["shell"], vec!["shell", "--switch"]] {
            let mut test_env = crate::scopes::test_env::TestEnv::new(&[
                ("IN_NIX_SHELL", Some("impure")),
                ("DX_ALLOW_NESTED", None),
                ("DX_DISABLE_AUTOSWITCH", None),
                ("DX_FORCE_WARPIFY", None),
                ("DX_DISABLE_WARPIFY_AUTO", Some("1")),
                ("NIX_SYSTEM", Some("x86_64-linux")),
                // A switch looks for Nix here. Finding none, it fails instead of replacing
                // the test process.
                ("PATH", Some("/nonexistent")),
            ]);
            let nix = test_env.fake_program("nix");
            test_env.set("DX_NIX_PATH", nix.to_str());

            let words = [options, vec!["--", "echo", "hello"]].concat();
            let line = <Line as clap::Parser>::parse_from(words);
            line.run.exec().unwrap();

            let calls = test_env.calls("nix");
            assert!(calls.contains("-c echo hello"), "{calls}");
        }
    }

    #[test]
    fn allowing_nesting_does_not_turn_the_warp_hook_on() {
        let mut test_env = crate::scopes::test_env::TestEnv::new(&[
            ("DX_ALLOW_NESTED", Some("1")),
            ("DX_FORCE_WARPIFY", None),
            ("DX_DISABLE_WARPIFY_AUTO", Some("1")),
            ("NIX_SYSTEM", Some("x86_64-linux")),
        ]);
        let nix = test_env.fake_program("nix");
        test_env.set("DX_NIX_PATH", nix.to_str());

        let run = Run {
            attr: ".#pure".to_string(),
            pure: true,
            impure: false,
            profile: None,
            switch: false,
            warpify: false,
            wip: false,
            args: vec!["echo".to_string(), "hello".to_string()],
        };
        run.exec().unwrap();

        let calls = test_env.calls("nix");
        assert!(calls.contains("-c echo hello"), "{calls}");
        assert!(!calls.contains("DX_WARPIFY"), "{calls}");
    }

    /// Run git in a made-up repository; its settings do not come from the user's own.
    fn git(args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    /// A made-up repository with one commit, as the current folder, and a stand-in Nix outside it.
    fn repo_with_fake_nix() -> crate::scopes::test_env::TestEnv {
        let mut test_env = crate::scopes::test_env::TestEnv::new(&[
            ("DX_ALLOW_NESTED", Some("1")),
            ("DX_FORCE_WARPIFY", None),
            ("DX_DISABLE_WARPIFY_AUTO", Some("1")),
            ("NIX_SYSTEM", Some("x86_64-linux")),
            // `dx run shell` calls git itself, and a stash needs a name and an address
            ("GIT_AUTHOR_NAME", Some("Test")),
            ("GIT_AUTHOR_EMAIL", Some("test@example.com")),
            ("GIT_COMMITTER_NAME", Some("Test")),
            ("GIT_COMMITTER_EMAIL", Some("test@example.com")),
        ]);
        let nix = test_env.fake_program("nix");
        test_env.set("DX_NIX_PATH", nix.to_str());

        std::fs::create_dir("repo").unwrap();
        std::env::set_current_dir("repo").unwrap();
        git(&["init", "--quiet"]);
        std::fs::write("tracked.txt", "old\n").unwrap();
        std::fs::write("staged.txt", "old\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "--quiet", "-m", "first"]);
        test_env
    }

    /// Change one tracked file, stage another, and add a file git does not know.
    fn leave_unsaved_work() {
        std::fs::write("tracked.txt", "new\n").unwrap();
        std::fs::write("staged.txt", "new\n").unwrap();
        git(&["add", "staged.txt"]);
        std::fs::write("untracked.txt", "new\n").unwrap();
    }

    const UNSAVED_STATUS: &str = "M  staged.txt\n M tracked.txt\n?? untracked.txt\n";

    fn assert_work_is_there() {
        assert_eq!(git(&["status", "--porcelain"]), UNSAVED_STATUS);
        for file in ["tracked.txt", "staged.txt", "untracked.txt"] {
            assert_eq!(std::fs::read_to_string(file).unwrap(), "new\n", "{file}");
        }
    }

    /// `dx run shell <options> -- echo hello`, read as the command line reads it.
    fn run_shell(options: &[&str]) -> Result<()> {
        #[derive(clap::Parser)]
        struct Line {
            #[command(flatten)]
            run: Run,
        }
        let mut words = vec!["shell", "--pure"];
        words.extend(options);
        words.extend(["--", "echo", "hello"]);
        let line = <Line as clap::Parser>::try_parse_from(words);
        line.unwrap_or_else(|e| panic!("{e}")).run.exec()
    }

    #[test]
    fn unsaved_work_is_refused_and_left_alone() {
        let test_env = repo_with_fake_nix();
        leave_unsaved_work();

        let result = run_shell(&[]);

        assert_work_is_there();
        assert_eq!(git(&["stash", "list"]), "");
        assert_eq!(test_env.calls("nix"), "");
        let message = result.unwrap_err().to_string();
        for words in [
            "changed: tracked.txt",
            "staged: staged.txt",
            "new: untracked.txt",
            "git commit",
            "--wip",
        ] {
            assert!(message.contains(words), "no {words:?} in: {message}");
        }
    }

    #[test]
    fn each_kind_of_unsaved_work_is_refused_alone() {
        for kind in ["tracked", "staged", "untracked"] {
            let test_env = repo_with_fake_nix();
            let file = format!("{kind}.txt");
            std::fs::write(&file, "new\n").unwrap();
            if kind == "staged" {
                git(&["add", &file]);
            }
            let before = git(&["status", "--porcelain"]);

            assert!(run_shell(&[]).is_err(), "{kind}");

            assert_eq!(git(&["status", "--porcelain"]), before);
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "new\n");
            assert_eq!(git(&["stash", "list"]), "");
            assert_eq!(test_env.calls("nix"), "");
        }
    }

    #[test]
    fn wip_stashes_the_work_and_runs_the_command() {
        let test_env = repo_with_fake_nix();
        leave_unsaved_work();

        run_shell(&["--wip"]).unwrap();

        assert_eq!(git(&["status", "--porcelain"]), "");
        assert_eq!(std::fs::read_to_string("tracked.txt").unwrap(), "old\n");
        let stashes = git(&["stash", "list"]);
        assert_eq!(stashes.lines().count(), 1, "{stashes}");
        assert!(stashes.contains("dx-auto-stash-"), "{stashes}");
        assert!(test_env.calls("nix").contains("-c echo hello"));
    }

    #[test]
    fn the_printed_line_brings_the_work_back_past_a_newer_stash() {
        let _test_env = repo_with_fake_nix();
        leave_unsaved_work();
        run_shell(&["--wip"]).unwrap();
        let id = git(&["stash", "list", "--format=%H"]);
        std::fs::write("tracked.txt", "newer\n").unwrap();
        git(&["stash", "push", "--quiet"]);

        let restored = std::process::Command::new("sh")
            .args(["-c", &restore_line(id.trim())])
            .output()
            .unwrap();

        assert!(restored.status.success(), "{restored:?}");
        assert_work_is_there();
    }

    #[test]
    fn a_clean_tree_runs_the_command_and_stashes_nothing() {
        for options in [vec![], vec!["--wip"]] {
            let test_env = repo_with_fake_nix();

            run_shell(&options).unwrap();

            assert_eq!(git(&["stash", "list"]), "");
            assert!(test_env.calls("nix").contains("-c echo hello"));
        }
    }

    #[test]
    fn test_resolve_warpify_precedence() {
        // CLI flag always wins
        assert!(resolve_warpify_with_env(true, None, false, true));
        assert!(resolve_warpify_with_env(
            true,
            Some("NotWarp"),
            false,
            false
        ));

        // Disabled auto blocks Warp terminal unless CLI flag true
        assert!(!resolve_warpify_with_env(
            false,
            Some("WarpTerminal"),
            false,
            true
        ));

        // Force wins over auto-disable
        assert!(resolve_warpify_with_env(
            false,
            Some("NotWarp"),
            true,
            false
        ));
        assert!(resolve_warpify_with_env(
            false,
            Some("WarpTerminal"),
            true,
            true
        ));

        // Plain Warp detection
        assert!(resolve_warpify_with_env(
            false,
            Some("WarpTerminal"),
            false,
            false
        ));
        assert!(!resolve_warpify_with_env(
            false,
            Some("iTerm.app"),
            false,
            false
        ));
        assert!(!resolve_warpify_with_env(false, None, false, false));

        // Other terminal apps should not trigger
        assert!(!resolve_warpify_with_env(
            false,
            Some("Terminal.app"),
            false,
            false
        ));
        assert!(!resolve_warpify_with_env(
            false,
            Some("Alacritty"),
            false,
            false
        ));
        assert!(!resolve_warpify_with_env(
            false,
            Some("xterm"),
            false,
            false
        ));
    }
}
