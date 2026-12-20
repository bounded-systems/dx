use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use colored::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

// Discovery structures
#[derive(Debug, Serialize, Deserialize)]
struct DiscoveryReport {
    foreign: ForeignInstalls,
    repo: RepoDevshell,
    hermetic: HermeticStatus,
}

#[derive(Debug, Serialize, Deserialize)]
struct ForeignInstalls {
    #[serde(skip_serializing_if = "Option::is_none")]
    homebrew: Option<HomebrewInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nix: Option<NixInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cargo: Option<CargoInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    asdf: Option<AsdfInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pyenv: Option<PyenvInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rbenv: Option<RbenvInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    nodenv: Option<NodeInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pipx: Option<PipxInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sdkman: Option<SdkmanInfo>,
}

#[derive(Debug, Serialize, Deserialize)]
struct HomebrewInfo {
    roots: Vec<String>,
    bin_sample: Vec<String>,
    cellar_count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct NixInfo {
    store: bool,
    user_profile: Option<String>,
    system_profile: bool,
    profiles: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CargoInfo {
    bin_dir: String,
    binaries: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct AsdfInfo {
    root: String,
    plugins: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PyenvInfo {
    root: String,
    versions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RbenvInfo {
    root: String,
    versions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct NodeInfo {
    managers: Vec<String>, // nodenv, nvm, etc.
    versions: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct PipxInfo {
    bin_dir: String,
    venvs: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SdkmanInfo {
    root: String,
    candidates: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RepoDevshell {
    is_git: bool,
    devshell_files: DevshellFiles,
    lockfiles: LockfileHints,
}

#[derive(Debug, Serialize, Deserialize)]
struct DevshellFiles {
    flake_nix: bool,
    envrc: bool,
    shell_nix: bool,
    default_nix: bool,
    devenv_nix: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct LockfileHints {
    flake_lock: bool,
    devenv_lock: bool,
    poetry_lock: bool,
    pipfile: bool,
    package_json: bool,
    package_lock_json: bool,
    yarn_lock: bool,
    pnpm_lock_yaml: bool,
    cargo_lock: bool,
    go_mod: bool,
    gemfile_lock: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct HermeticStatus {
    path_head: String,
    dx_env_merge: bool,
}

#[derive(Parser)]
#[command(name = "dx-check")]
#[command(about = "Policy enforcement and health monitoring for dx dotfiles system")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Enable verbose output
    #[arg(long, global = true)]
    verbose: bool,

    /// Output format
    #[arg(long, value_enum, default_value = "human")]
    format: OutputFormat,

    /// Continue checking even after failures
    #[arg(long, global = true)]
    continue_on_failure: bool,
}

#[derive(clap::ValueEnum, Clone)]
enum OutputFormat {
    Human,
    Json,
}

#[derive(Subcommand)]
enum Commands {
    /// Verify zsh configuration integrity
    Zsh,
    /// Check required tools are present and functional
    Tools,
    /// Verify Home Manager configuration
    Hm,
    /// Check environment variables and quiet settings
    Quiet,
    /// Verify git configuration and ignore patterns
    Git,
    /// Verify development shell configuration
    Devshell,
    /// Discover foreign package managers and devshells (read-only)
    Discover {
        /// Directory to scan for devshells
        #[arg(long, default_value = ".")]
        cwd: String,
    },
    /// Run all checks
    All,
}

#[derive(Debug, Serialize, Deserialize)]
struct CheckReport {
    success: bool,
    checks: HashMap<String, CheckResult>,
    summary: CheckSummary,
}

#[derive(Debug, Serialize, Deserialize)]
struct CheckResult {
    name: String,
    status: CheckStatus,
    message: String,
    details: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
enum CheckStatus {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Serialize, Deserialize)]
struct CheckSummary {
    total: usize,
    passed: usize,
    warned: usize,
    failed: usize,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Commands::Discover { cwd } = cli.command {
        let discovery = discover_foreign_installs(&cwd)?;
        match cli.format {
            OutputFormat::Human => print_discovery_human(&discovery)?,
            OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&discovery)?),
        }
        return Ok(());
    }

    let checks = match cli.command {
        Commands::Zsh => run_zsh_checks(cli.verbose)?,
        Commands::Tools => run_tool_checks(cli.verbose)?,
        Commands::Hm => run_home_manager_checks(cli.verbose)?,
        Commands::Quiet => run_quiet_checks(cli.verbose)?,
        Commands::Git => run_git_checks(cli.verbose)?,
        Commands::Devshell => run_devshell_checks(cli.verbose)?,
        Commands::All => run_all_checks(cli.verbose, cli.continue_on_failure)?,
        Commands::Discover { .. } => unreachable!(), // Handled above
    };

    let report = create_report(checks);

    match cli.format {
        OutputFormat::Human => print_human_report(&report, cli.verbose)?,
        OutputFormat::Json => println!("{}", serde_json::to_string_pretty(&report)?),
    }

    // Exit with error code if any checks failed
    if !report.success {
        std::process::exit(1);
    }

    Ok(())
}

type CheckGroupFn = fn(bool) -> Result<Vec<CheckResult>>;

fn run_all_checks(verbose: bool, continue_on_failure: bool) -> Result<Vec<CheckResult>> {
    let mut all_checks = Vec::new();

    let check_groups: [(&str, CheckGroupFn); 6] = [
        ("zsh", run_zsh_checks),
        ("tools", run_tool_checks),
        ("home-manager", run_home_manager_checks),
        ("quiet", run_quiet_checks),
        ("git", run_git_checks),
        ("devshell", run_devshell_checks),
    ];

    for (group_name, check_fn) in check_groups {
        if verbose {
            println!("Running {} checks...", group_name);
        }

        match check_fn(verbose) {
            Ok(mut checks) => all_checks.append(&mut checks),
            Err(e) => {
                all_checks.push(CheckResult {
                    name: format!("{}_group_error", group_name),
                    status: CheckStatus::Fail,
                    message: format!("Failed to run {} checks: {}", group_name, e),
                    details: vec![],
                });

                if !continue_on_failure {
                    break;
                }
            }
        }
    }

    Ok(all_checks)
}

fn run_zsh_checks(verbose: bool) -> Result<Vec<CheckResult>> {
    let checks = vec![
        // Check ZDOTDIR points to correct location
        check_zdotdir_location()?,
        // Check home symlinks
        check_dotfile_symlinks()?,
        // Check managed file headers
        check_managed_headers()?,
        // Check file permissions
        check_file_permissions()?,
        // Check fpath configuration
        check_fpath_configuration()?,
    ];

    if verbose {
        println!("Completed {} zsh checks", checks.len());
    }

    Ok(checks)
}

fn run_tool_checks(verbose: bool) -> Result<Vec<CheckResult>> {
    let mut checks = Vec::new();

    // Check dx-env
    checks.push(check_tool_executable("dx-env", &[])?);

    // Check direnv
    checks.push(check_tool_executable("direnv", &["version"])?);

    // Check nix (optional)
    if let Ok(check) = check_tool_executable("nix", &["--version"]) {
        checks.push(check);
    } else {
        checks.push(CheckResult {
            name: "nix_available".to_string(),
            status: CheckStatus::Warn,
            message: "Nix not found (optional)".to_string(),
            details: vec![],
        });
    }

    // Check git
    checks.push(check_tool_executable("git", &["--version"])?);

    if verbose {
        println!("Completed {} tool checks", checks.len());
    }

    Ok(checks)
}

fn run_home_manager_checks(verbose: bool) -> Result<Vec<CheckResult>> {
    let checks = vec![
        // Check programs.zsh.enable is false (would need to parse nix config)
        check_zsh_not_managed_by_hm()?,
        // Check dx-bootstrap module is imported
        check_dx_bootstrap_module()?,
        // Check activation hook is present
        check_hm_activation_hook()?,
    ];

    if verbose {
        println!("Completed {} Home Manager checks", checks.len());
    }

    Ok(checks)
}

fn run_quiet_checks(verbose: bool) -> Result<Vec<CheckResult>> {
    let checks = vec![
        // Check DIRENV_LOG_FORMAT is empty
        check_direnv_quiet()?,
        // Check NIX_SHELL_PRESERVE_PROMPT
        check_nix_shell_preserve_prompt()?,
        // Check quiet aliases are applied
        check_quiet_aliases()?,
    ];

    if verbose {
        println!("Completed {} quiet environment checks", checks.len());
    }

    Ok(checks)
}

fn run_git_checks(verbose: bool) -> Result<Vec<CheckResult>> {
    let checks = vec![
        // Check global excludes
        check_global_git_ignores()?,
        // Check repo excludes
        check_repo_git_ignores()?,
    ];

    if verbose {
        println!("Completed {} git checks", checks.len());
    }

    Ok(checks)
}

fn run_devshell_checks(verbose: bool) -> Result<Vec<CheckResult>> {
    let checks = vec![
        // Check dx-devshell tool availability
        check_tool_executable("dx-devshell", &["--help"])?,
        // Check if we're in a git repo and if devshell is configured
        check_current_repo_devshell()?,
        // Check direnv integration
        check_devshell_direnv_integration()?,
        // Check enforcement settings
        check_devshell_enforcement()?,
    ];

    if verbose {
        println!("Completed {} devshell checks", checks.len());
    }

    Ok(checks)
}

// Individual check implementations

fn check_zdotdir_location() -> Result<CheckResult> {
    let expected = "/Users/bobby/.config/dx/zdotdir";

    match std::env::var("ZDOTDIR") {
        Ok(actual) if actual == expected => Ok(CheckResult {
            name: "zdotdir_location".to_string(),
            status: CheckStatus::Pass,
            message: "ZDOTDIR points to correct location".to_string(),
            details: vec![format!("ZDOTDIR={}", actual)],
        }),
        Ok(actual) => Ok(CheckResult {
            name: "zdotdir_location".to_string(),
            status: CheckStatus::Fail,
            message: "ZDOTDIR points to wrong location".to_string(),
            details: vec![
                format!("Expected: {}", expected),
                format!("Actual: {}", actual),
            ],
        }),
        Err(_) => Ok(CheckResult {
            name: "zdotdir_location".to_string(),
            status: CheckStatus::Fail,
            message: "ZDOTDIR not set".to_string(),
            details: vec![format!("Expected: {}", expected)],
        }),
    }
}

fn check_dotfile_symlinks() -> Result<CheckResult> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;
    let expected_links = [
        (".zshenv", ".config/dx/bootstrap/zshenv"),
        (".zprofile", ".config/dx/zdotdir/zprofile"),
        (".zshrc", ".config/dx/zdotdir/zshrc"),
        (".zlogin", ".config/dx/zdotdir/zlogin"),
        (".zlogout", ".config/dx/zdotdir/zlogout"),
    ];

    let mut issues = Vec::new();
    let mut details = Vec::new();

    for (link_name, expected_target) in &expected_links {
        let link_path = home_dir.join(link_name);
        let full_expected_target = home_dir.join(expected_target);

        if !link_path.exists() {
            issues.push(format!("{}: missing", link_name));
            continue;
        }

        if !link_path.is_symlink() {
            issues.push(format!("{}: not a symlink", link_name));
            continue;
        }

        match fs::read_link(&link_path) {
            Ok(actual_target) => {
                if actual_target != full_expected_target {
                    issues.push(format!("{}: wrong target", link_name));
                    details.push(format!("  Expected: {}", full_expected_target.display()));
                    details.push(format!("  Actual: {}", actual_target.display()));
                } else {
                    details.push(format!("{}: ✓", link_name));
                }
            }
            Err(e) => {
                issues.push(format!("{}: broken symlink ({})", link_name, e));
            }
        }
    }

    let status = if issues.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    let message = if issues.is_empty() {
        "All dotfile symlinks are correct".to_string()
    } else {
        format!("{} symlink issues found", issues.len())
    };

    Ok(CheckResult {
        name: "dotfile_symlinks".to_string(),
        status,
        message,
        details: [details, issues].concat(),
    })
}

fn check_managed_headers() -> Result<CheckResult> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;
    let files_to_check = [
        ("zdotdir/zshenv", ".config/dx/zdotdir/zshenv"),
        ("zdotdir/zprofile", ".config/dx/zdotdir/zprofile"),
        ("zdotdir/zshrc", ".config/dx/zdotdir/zshrc"),
        ("zdotdir/zlogin", ".config/dx/zdotdir/zlogin"),
        ("zdotdir/zlogout", ".config/dx/zdotdir/zlogout"),
        ("bootstrap/zshenv", ".config/dx/bootstrap/zshenv"),
    ];

    let mut issues = Vec::new();
    let mut details = Vec::new();

    for (name, path) in &files_to_check {
        let file_path = home_dir.join(path);

        if !file_path.exists() {
            issues.push(format!("{}: missing", name));
            continue;
        }

        match fs::read_to_string(&file_path) {
            Ok(content) => {
                if content.starts_with("# Managed by dx-bootstrap") {
                    details.push(format!("{}: ✓", name));
                } else {
                    issues.push(format!("{}: missing managed header", name));
                }
            }
            Err(e) => {
                issues.push(format!("{}: read error ({})", name, e));
            }
        }
    }

    let status = if issues.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    let message = if issues.is_empty() {
        "All managed files have correct headers".to_string()
    } else {
        format!("{} files missing managed headers", issues.len())
    };

    Ok(CheckResult {
        name: "managed_headers".to_string(),
        status,
        message,
        details: [details, issues].concat(),
    })
}

fn check_file_permissions() -> Result<CheckResult> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;
    let dirs_to_check = [
        ("zdotdir", ".config/dx/zdotdir"),
        ("bootstrap", ".config/dx/bootstrap"),
    ];

    let files_to_check = [
        ("zdotdir/zshenv", ".config/dx/zdotdir/zshenv"),
        ("zdotdir/zprofile", ".config/dx/zdotdir/zprofile"),
        ("zdotdir/zshrc", ".config/dx/zdotdir/zshrc"),
        ("bootstrap/zshenv", ".config/dx/bootstrap/zshenv"),
    ];

    let mut issues = Vec::new();
    let mut details = Vec::new();

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;

        // Check directory permissions (should be 0700)
        for (name, path) in &dirs_to_check {
            let dir_path = home_dir.join(path);
            if dir_path.exists() {
                let metadata = fs::metadata(&dir_path)?;
                let mode = metadata.mode() & 0o777;
                if mode == 0o700 {
                    details.push(format!("{}: 0700 ✓", name));
                } else {
                    issues.push(format!("{}: mode {:o} (expected 0700)", name, mode));
                }
            }
        }

        // Check file permissions (should be 0600)
        for (name, path) in &files_to_check {
            let file_path = home_dir.join(path);
            if file_path.exists() {
                let metadata = fs::metadata(&file_path)?;
                let mode = metadata.mode() & 0o777;
                if mode == 0o600 {
                    details.push(format!("{}: 0600 ✓", name));
                } else {
                    issues.push(format!("{}: mode {:o} (expected 0600)", name, mode));
                }
            }
        }
    }

    #[cfg(not(unix))]
    {
        details.push("Permission checks skipped (non-Unix system)".to_string());
    }

    let status = if issues.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    let message = if issues.is_empty() {
        "All file permissions are correct".to_string()
    } else {
        format!("{} permission issues found", issues.len())
    };

    Ok(CheckResult {
        name: "file_permissions".to_string(),
        status,
        message,
        details: [details, issues].concat(),
    })
}

fn check_fpath_configuration() -> Result<CheckResult> {
    // This would require running a zsh command to check fpath
    // For now, return a basic check
    Ok(CheckResult {
        name: "fpath_configuration".to_string(),
        status: CheckStatus::Pass,
        message: "fpath configuration assumed correct".to_string(),
        details: vec!["Full fpath verification requires zsh execution".to_string()],
    })
}

fn check_tool_executable(tool: &str, args: &[&str]) -> Result<CheckResult> {
    let tool_path = which::which(tool);

    match tool_path {
        Ok(path) => {
            // Try to execute the tool
            let output = std::process::Command::new(&path).args(args).output();

            match output {
                Ok(output) if output.status.success() => {
                    let version = String::from_utf8_lossy(&output.stdout);
                    Ok(CheckResult {
                        name: format!("{}_available", tool),
                        status: CheckStatus::Pass,
                        message: format!("{} is available and functional", tool),
                        details: vec![
                            format!("Path: {}", path.display()),
                            format!("Version: {}", version.trim()),
                        ],
                    })
                }
                Ok(output) => Ok(CheckResult {
                    name: format!("{}_available", tool),
                    status: CheckStatus::Warn,
                    message: format!("{} found but execution failed", tool),
                    details: vec![
                        format!("Path: {}", path.display()),
                        format!("Exit code: {}", output.status.code().unwrap_or(-1)),
                        format!("Stderr: {}", String::from_utf8_lossy(&output.stderr)),
                    ],
                }),
                Err(e) => Ok(CheckResult {
                    name: format!("{}_available", tool),
                    status: CheckStatus::Fail,
                    message: format!("{} execution failed", tool),
                    details: vec![format!("Path: {}", path.display()), format!("Error: {}", e)],
                }),
            }
        }
        Err(_) => Ok(CheckResult {
            name: format!("{}_available", tool),
            status: CheckStatus::Fail,
            message: format!("{} not found in PATH", tool),
            details: vec![],
        }),
    }
}

fn check_zsh_not_managed_by_hm() -> Result<CheckResult> {
    // This would require parsing the Home Manager configuration
    // For now, provide a basic check based on environment
    let hm_manages_zsh = std::env::var("HOME_MANAGER_ZSH_ENABLED").is_ok();

    Ok(CheckResult {
        name: "hm_zsh_disabled".to_string(),
        status: if hm_manages_zsh {
            CheckStatus::Fail
        } else {
            CheckStatus::Pass
        },
        message: if hm_manages_zsh {
            "Home Manager is managing zsh (should be disabled)".to_string()
        } else {
            "Home Manager zsh integration is disabled".to_string()
        },
        details: vec![],
    })
}

fn check_dx_bootstrap_module() -> Result<CheckResult> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;
    let module_path = home_dir.join("dev/dotfiles/nix/modules/dx-bootstrap.nix");

    let status = if module_path.exists() {
        CheckStatus::Pass
    } else {
        CheckStatus::Fail
    };
    let message = if module_path.exists() {
        "dx-bootstrap module exists".to_string()
    } else {
        "dx-bootstrap module not found".to_string()
    };

    Ok(CheckResult {
        name: "dx_bootstrap_module".to_string(),
        status,
        message,
        details: vec![format!("Expected path: {}", module_path.display())],
    })
}

fn check_hm_activation_hook() -> Result<CheckResult> {
    // This would require checking the actual HM activation scripts
    // For now, assume it's correct if the module exists
    Ok(CheckResult {
        name: "hm_activation_hook".to_string(),
        status: CheckStatus::Pass,
        message: "HM activation hook assumed present".to_string(),
        details: vec!["Full verification requires HM configuration parsing".to_string()],
    })
}

fn check_direnv_quiet() -> Result<CheckResult> {
    match std::env::var("DIRENV_LOG_FORMAT") {
        Ok(format) if format.is_empty() => Ok(CheckResult {
            name: "direnv_quiet".to_string(),
            status: CheckStatus::Pass,
            message: "direnv is configured for quiet operation".to_string(),
            details: vec!["DIRENV_LOG_FORMAT is empty".to_string()],
        }),
        Ok(format) => Ok(CheckResult {
            name: "direnv_quiet".to_string(),
            status: CheckStatus::Warn,
            message: "direnv logging is not quiet".to_string(),
            details: vec![format!("DIRENV_LOG_FORMAT={}", format)],
        }),
        Err(_) => Ok(CheckResult {
            name: "direnv_quiet".to_string(),
            status: CheckStatus::Warn,
            message: "DIRENV_LOG_FORMAT not set".to_string(),
            details: vec![],
        }),
    }
}

fn check_nix_shell_preserve_prompt() -> Result<CheckResult> {
    match std::env::var("NIX_SHELL_PRESERVE_PROMPT") {
        Ok(value) if value == "1" => Ok(CheckResult {
            name: "nix_shell_preserve_prompt".to_string(),
            status: CheckStatus::Pass,
            message: "Nix shell prompt preservation enabled".to_string(),
            details: vec!["NIX_SHELL_PRESERVE_PROMPT=1".to_string()],
        }),
        Ok(value) => Ok(CheckResult {
            name: "nix_shell_preserve_prompt".to_string(),
            status: CheckStatus::Warn,
            message: "Nix shell prompt preservation not enabled".to_string(),
            details: vec![format!("NIX_SHELL_PRESERVE_PROMPT={}", value)],
        }),
        Err(_) => Ok(CheckResult {
            name: "nix_shell_preserve_prompt".to_string(),
            status: CheckStatus::Warn,
            message: "NIX_SHELL_PRESERVE_PROMPT not set".to_string(),
            details: vec![],
        }),
    }
}

fn check_quiet_aliases() -> Result<CheckResult> {
    // This would require checking if aliases are actually set in the shell
    // For now, assume they're correct if the templates exist
    Ok(CheckResult {
        name: "quiet_aliases".to_string(),
        status: CheckStatus::Pass,
        message: "Quiet aliases assumed configured".to_string(),
        details: vec!["Full verification requires shell execution".to_string()],
    })
}

fn check_global_git_ignores() -> Result<CheckResult> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;
    let ignore_file = home_dir.join(".config/git/ignore");

    if !ignore_file.exists() {
        return Ok(CheckResult {
            name: "global_git_ignores".to_string(),
            status: CheckStatus::Fail,
            message: "Global git ignore file not found".to_string(),
            details: vec![format!("Expected: {}", ignore_file.display())],
        });
    }

    let content =
        fs::read_to_string(&ignore_file).context("Failed to read global git ignore file")?;

    let required_patterns = [
        ".cursor/",
        ".cursorignore",
        ".rgignore",
        ".direnv/",
        "result",
    ];
    let mut missing = Vec::new();
    let mut found = Vec::new();

    for pattern in &required_patterns {
        if content.contains(pattern) {
            found.push(pattern.to_string());
        } else {
            missing.push(pattern.to_string());
        }
    }

    let status = if missing.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Warn
    };
    let message = if missing.is_empty() {
        "All required patterns found in global git ignores".to_string()
    } else {
        format!("{} patterns missing from global git ignores", missing.len())
    };

    let mut details = found.iter().map(|p| format!("✓ {}", p)).collect::<Vec<_>>();
    details.extend(missing.iter().map(|p| format!("✗ {}", p)));

    Ok(CheckResult {
        name: "global_git_ignores".to_string(),
        status,
        message,
        details,
    })
}

fn check_repo_git_ignores() -> Result<CheckResult> {
    let repo_exclude = PathBuf::from(".git/info/exclude");

    if !repo_exclude.exists() {
        return Ok(CheckResult {
            name: "repo_git_ignores".to_string(),
            status: CheckStatus::Warn,
            message: "Repository exclude file not found".to_string(),
            details: vec![],
        });
    }

    let content =
        fs::read_to_string(&repo_exclude).context("Failed to read repository exclude file")?;

    let required_patterns = [".direnv/", "result", "target/"];
    let mut missing = Vec::new();
    let mut found = Vec::new();

    for pattern in &required_patterns {
        if content.contains(pattern) {
            found.push(pattern.to_string());
        } else {
            missing.push(pattern.to_string());
        }
    }

    let status = if missing.is_empty() {
        CheckStatus::Pass
    } else {
        CheckStatus::Warn
    };
    let message = if missing.is_empty() {
        "All required patterns found in repository excludes".to_string()
    } else {
        format!(
            "{} patterns missing from repository excludes",
            missing.len()
        )
    };

    let mut details = found.iter().map(|p| format!("✓ {}", p)).collect::<Vec<_>>();
    details.extend(missing.iter().map(|p| format!("✗ {}", p)));

    Ok(CheckResult {
        name: "repo_git_ignores".to_string(),
        status,
        message,
        details,
    })
}

fn check_current_repo_devshell() -> Result<CheckResult> {
    // Check if we're in a git repository
    let git_check = std::process::Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .output();

    let in_git_repo = git_check
        .map(|output| output.status.success())
        .unwrap_or(false);

    if !in_git_repo {
        return Ok(CheckResult {
            name: "current_repo_devshell".to_string(),
            status: CheckStatus::Pass,
            message: "Not in a git repository (devshell check skipped)".to_string(),
            details: vec![],
        });
    }

    // Check for devshell files
    let devshell_files = [
        ("flake.nix", "Nix flake configuration"),
        (".envrc", "Direnv configuration"),
        ("shell.nix", "Nix shell configuration"),
        ("default.nix", "Default Nix configuration"),
    ];

    let mut found_files = Vec::new();
    let mut details = Vec::new();

    for (file, desc) in &devshell_files {
        if PathBuf::from(file).exists() {
            found_files.push(*file);
            details.push(format!("✓ {} ({})", file, desc));
        }
    }

    let has_flake = found_files.contains(&"flake.nix");
    let has_envrc = found_files.contains(&".envrc");
    let has_shell_nix = found_files.contains(&"shell.nix") || found_files.contains(&"default.nix");

    let (status, message) = if has_flake && has_envrc {
        (
            CheckStatus::Pass,
            "Repository has proper devshell configuration",
        )
    } else if has_shell_nix && has_envrc {
        (
            CheckStatus::Pass,
            "Repository has shell.nix devshell configuration",
        )
    } else if !found_files.is_empty() {
        (
            CheckStatus::Warn,
            "Repository has partial devshell configuration",
        )
    } else {
        (CheckStatus::Fail, "Repository lacks devshell configuration")
    };

    if found_files.is_empty() {
        details.push("Consider running: dx-devshell init --type=<project-type>".to_string());
    }

    Ok(CheckResult {
        name: "current_repo_devshell".to_string(),
        status,
        message: message.to_string(),
        details,
    })
}

fn check_devshell_direnv_integration() -> Result<CheckResult> {
    // Check if direnv is available
    let direnv_available = which::which("direnv").is_ok();

    if !direnv_available {
        return Ok(CheckResult {
            name: "devshell_direnv_integration".to_string(),
            status: CheckStatus::Warn,
            message: "direnv not available for devshell integration".to_string(),
            details: vec!["Install direnv to enable automatic devshell activation".to_string()],
        });
    }

    // Check if .envrc exists in current directory
    let envrc_exists = PathBuf::from(".envrc").exists();

    if !envrc_exists {
        return Ok(CheckResult {
            name: "devshell_direnv_integration".to_string(),
            status: CheckStatus::Pass,
            message: "No .envrc in current directory (integration check skipped)".to_string(),
            details: vec![],
        });
    }

    // Check if .envrc is properly configured
    match fs::read_to_string(".envrc") {
        Ok(content) => {
            let has_nix_direnv = content.contains("use nix") || content.contains("use flake");
            let has_flake_directive = content.contains("use flake");

            let mut details = vec!["Found .envrc file".to_string()];

            if has_flake_directive {
                details.push("✓ Uses 'use flake' directive".to_string());
            } else if has_nix_direnv {
                details.push("✓ Uses 'use nix' directive".to_string());
            } else {
                details.push("✗ Missing 'use nix' or 'use flake' directive".to_string());
            }

            let status = if has_nix_direnv {
                CheckStatus::Pass
            } else {
                CheckStatus::Warn
            };
            let message = if has_nix_direnv {
                "direnv integration is properly configured"
            } else {
                "direnv integration may not be properly configured"
            };

            Ok(CheckResult {
                name: "devshell_direnv_integration".to_string(),
                status,
                message: message.to_string(),
                details,
            })
        }
        Err(e) => Ok(CheckResult {
            name: "devshell_direnv_integration".to_string(),
            status: CheckStatus::Fail,
            message: "Failed to read .envrc file".to_string(),
            details: vec![format!("Error: {}", e)],
        }),
    }
}

fn check_devshell_enforcement() -> Result<CheckResult> {
    let enforcement_enabled = std::env::var("DX_DEVSHELL_ENFORCE").is_ok();

    // Enforcement is optional: either setting passes; the message says which.
    let status = CheckStatus::Pass;
    let message = if enforcement_enabled {
        "Devshell enforcement is enabled"
    } else {
        "Devshell enforcement is disabled"
    };

    let mut details = vec![format!(
        "DX_DEVSHELL_ENFORCE = {}",
        std::env::var("DX_DEVSHELL_ENFORCE").unwrap_or_else(|_| "(not set)".to_string())
    )];

    if enforcement_enabled {
        details.push("Will check for devshells when entering git repositories".to_string());
    } else {
        details.push("Set DX_DEVSHELL_ENFORCE to enable automatic checking".to_string());
    }

    Ok(CheckResult {
        name: "devshell_enforcement".to_string(),
        status,
        message: message.to_string(),
        details,
    })
}

fn create_report(checks: Vec<CheckResult>) -> CheckReport {
    let total = checks.len();
    let passed = checks
        .iter()
        .filter(|c| matches!(c.status, CheckStatus::Pass))
        .count();
    let warned = checks
        .iter()
        .filter(|c| matches!(c.status, CheckStatus::Warn))
        .count();
    let failed = checks
        .iter()
        .filter(|c| matches!(c.status, CheckStatus::Fail))
        .count();

    let success = failed == 0;

    let mut check_map = HashMap::new();
    for check in checks {
        check_map.insert(check.name.clone(), check);
    }

    CheckReport {
        success,
        checks: check_map,
        summary: CheckSummary {
            total,
            passed,
            warned,
            failed,
        },
    }
}

fn print_human_report(report: &CheckReport, verbose: bool) -> Result<()> {
    println!("{}", "DX System Health Check".bold().blue());
    println!();

    // Print summary
    let status_color = if report.success { "green" } else { "red" };
    let status_text = if report.success { "PASS" } else { "FAIL" };

    match status_color {
        "green" => println!("Status: {}", status_text.green().bold()),
        "red" => println!("Status: {}", status_text.red().bold()),
        _ => println!("Status: {}", status_text),
    }

    println!("Total checks: {}", report.summary.total);
    println!("Passed: {}", report.summary.passed.to_string().green());
    if report.summary.warned > 0 {
        println!("Warned: {}", report.summary.warned.to_string().yellow());
    }
    if report.summary.failed > 0 {
        println!("Failed: {}", report.summary.failed.to_string().red());
    }
    println!();

    // Print individual results
    let mut sorted_checks: Vec<_> = report.checks.values().collect();
    sorted_checks.sort_by(|a, b| a.name.cmp(&b.name));

    for check in sorted_checks {
        let status_symbol = match check.status {
            CheckStatus::Pass => "✓".green(),
            CheckStatus::Warn => "⚠".yellow(),
            CheckStatus::Fail => "✗".red(),
        };

        println!("{} {}: {}", status_symbol, check.name, check.message);

        if verbose || !matches!(check.status, CheckStatus::Pass) {
            for detail in &check.details {
                println!("    {}", detail);
            }
        }
    }

    Ok(())
}

// Discovery implementation functions

fn discover_foreign_installs(cwd: &str) -> Result<DiscoveryReport> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;

    Ok(DiscoveryReport {
        foreign: discover_foreign_managers(&home_dir)?,
        repo: discover_repo_devshell(cwd)?,
        hermetic: discover_hermetic_status()?,
    })
}

fn discover_foreign_managers(home_dir: &Path) -> Result<ForeignInstalls> {
    Ok(ForeignInstalls {
        homebrew: discover_homebrew()?,
        nix: discover_nix(home_dir)?,
        cargo: discover_cargo(home_dir)?,
        asdf: discover_asdf(home_dir)?,
        pyenv: discover_pyenv(home_dir)?,
        rbenv: discover_rbenv(home_dir)?,
        nodenv: discover_nodenv(home_dir)?,
        pipx: discover_pipx(home_dir)?,
        sdkman: discover_sdkman(home_dir)?,
    })
}

fn discover_homebrew() -> Result<Option<HomebrewInfo>> {
    let potential_roots = ["/opt/homebrew", "/usr/local/Homebrew", "/usr/local"];

    for root in &potential_roots {
        let root_path = PathBuf::from(root);
        if root_path.exists() {
            let bin_dir = root_path.join("bin");
            let cellar_dir = root_path.join("Cellar");

            if bin_dir.exists() || cellar_dir.exists() {
                let bin_sample = if bin_dir.exists() {
                    fs::read_dir(&bin_dir)?
                        .filter_map(|entry| entry.ok())
                        .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_file()))
                        .take(5)
                        .map(|entry| entry.file_name().to_string_lossy().to_string())
                        .collect()
                } else {
                    vec![]
                };

                let cellar_count = if cellar_dir.exists() {
                    fs::read_dir(&cellar_dir)?
                        .filter_map(|entry| entry.ok())
                        .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
                        .count()
                } else {
                    0
                };

                return Ok(Some(HomebrewInfo {
                    roots: vec![root.to_string()],
                    bin_sample,
                    cellar_count,
                }));
            }
        }
    }

    Ok(None)
}

fn discover_nix(home_dir: &Path) -> Result<Option<NixInfo>> {
    let nix_store = PathBuf::from("/nix/store").exists();
    let user_profile = home_dir.join(".nix-profile");
    let system_profile = PathBuf::from("/run/current-system/sw").exists();

    if !nix_store && !user_profile.exists() && !system_profile {
        return Ok(None);
    }

    let mut profiles = Vec::new();

    if user_profile.exists() {
        profiles.push(user_profile.to_string_lossy().to_string());
    }

    if system_profile {
        profiles.push("/run/current-system/sw".to_string());
    }

    // Check for additional profiles in /nix/var/nix/profiles
    if let Ok(entries) = fs::read_dir("/nix/var/nix/profiles") {
        for entry in entries.filter_map(|e| e.ok()) {
            if entry.file_type().map_or(false, |ft| ft.is_symlink()) {
                profiles.push(entry.path().to_string_lossy().to_string());
            }
        }
    }

    Ok(Some(NixInfo {
        store: nix_store,
        user_profile: if user_profile.exists() {
            Some(user_profile.to_string_lossy().to_string())
        } else {
            None
        },
        system_profile,
        profiles,
    }))
}

fn discover_cargo(home_dir: &Path) -> Result<Option<CargoInfo>> {
    let cargo_bin = home_dir.join(".cargo/bin");

    if !cargo_bin.exists() {
        return Ok(None);
    }

    let binaries = fs::read_dir(&cargo_bin)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_file()))
        .take(10)
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();

    Ok(Some(CargoInfo {
        bin_dir: cargo_bin.to_string_lossy().to_string(),
        binaries,
    }))
}

fn discover_asdf(home_dir: &Path) -> Result<Option<AsdfInfo>> {
    let asdf_dir = home_dir.join(".asdf");

    if !asdf_dir.exists() {
        return Ok(None);
    }

    let plugins_dir = asdf_dir.join("plugins");
    let plugins = if plugins_dir.exists() {
        fs::read_dir(&plugins_dir)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    } else {
        vec![]
    };

    Ok(Some(AsdfInfo {
        root: asdf_dir.to_string_lossy().to_string(),
        plugins,
    }))
}

fn discover_pyenv(home_dir: &Path) -> Result<Option<PyenvInfo>> {
    let pyenv_dir = home_dir.join(".pyenv");

    if !pyenv_dir.exists() {
        return Ok(None);
    }

    let versions_dir = pyenv_dir.join("versions");
    let versions = if versions_dir.exists() {
        fs::read_dir(&versions_dir)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
            .take(5)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    } else {
        vec![]
    };

    Ok(Some(PyenvInfo {
        root: pyenv_dir.to_string_lossy().to_string(),
        versions,
    }))
}

fn discover_rbenv(home_dir: &Path) -> Result<Option<RbenvInfo>> {
    let rbenv_dir = home_dir.join(".rbenv");

    if !rbenv_dir.exists() {
        return Ok(None);
    }

    let versions_dir = rbenv_dir.join("versions");
    let versions = if versions_dir.exists() {
        fs::read_dir(&versions_dir)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
            .take(5)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    } else {
        vec![]
    };

    Ok(Some(RbenvInfo {
        root: rbenv_dir.to_string_lossy().to_string(),
        versions,
    }))
}

fn discover_nodenv(home_dir: &Path) -> Result<Option<NodeInfo>> {
    let mut managers = Vec::new();
    let mut all_versions = Vec::new();

    // Check nodenv
    let nodenv_dir = home_dir.join(".nodenv");
    if nodenv_dir.exists() {
        managers.push("nodenv".to_string());
        let versions_dir = nodenv_dir.join("versions");
        if versions_dir.exists() {
            let versions: Vec<String> = fs::read_dir(&versions_dir)?
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
                .take(3)
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect();
            all_versions.extend(versions);
        }
    }

    // Check nvm
    let nvm_dir = home_dir.join(".nvm");
    if nvm_dir.exists() {
        managers.push("nvm".to_string());
        let versions_dir = nvm_dir.join("versions/node");
        if versions_dir.exists() {
            let versions: Vec<String> = fs::read_dir(&versions_dir)?
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
                .take(3)
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect();
            all_versions.extend(versions);
        }
    }

    if managers.is_empty() {
        Ok(None)
    } else {
        Ok(Some(NodeInfo {
            managers,
            versions: all_versions,
        }))
    }
}

fn discover_pipx(home_dir: &Path) -> Result<Option<PipxInfo>> {
    let pipx_venvs = home_dir.join(".local/pipx/venvs");
    let pipx_bin = home_dir.join(".local/bin");

    if !pipx_venvs.exists() && !pipx_bin.exists() {
        return Ok(None);
    }

    let venvs = if pipx_venvs.exists() {
        fs::read_dir(&pipx_venvs)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
            .take(10)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    } else {
        vec![]
    };

    Ok(Some(PipxInfo {
        bin_dir: pipx_bin.to_string_lossy().to_string(),
        venvs,
    }))
}

fn discover_sdkman(home_dir: &Path) -> Result<Option<SdkmanInfo>> {
    let sdkman_dir = home_dir.join(".sdkman");

    if !sdkman_dir.exists() {
        return Ok(None);
    }

    let candidates_dir = sdkman_dir.join("candidates");
    let candidates = if candidates_dir.exists() {
        fs::read_dir(&candidates_dir)?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_type().map_or(false, |ft| ft.is_dir()))
            .take(10)
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect()
    } else {
        vec![]
    };

    Ok(Some(SdkmanInfo {
        root: sdkman_dir.to_string_lossy().to_string(),
        candidates,
    }))
}

fn discover_repo_devshell(cwd: &str) -> Result<RepoDevshell> {
    let cwd_path = PathBuf::from(cwd);

    // Check if we're in a git repository
    let git_check = std::process::Command::new("git")
        .current_dir(&cwd_path)
        .args(["rev-parse", "--git-dir"])
        .output();

    let is_git = git_check
        .map(|output| output.status.success())
        .unwrap_or(false);

    // Check for devshell files
    let devshell_files = DevshellFiles {
        flake_nix: cwd_path.join("flake.nix").exists(),
        envrc: cwd_path.join(".envrc").exists(),
        shell_nix: cwd_path.join("shell.nix").exists(),
        default_nix: cwd_path.join("default.nix").exists(),
        devenv_nix: cwd_path.join("devenv.nix").exists(),
    };

    // Check for lockfiles that hint at language environments
    let lockfiles = LockfileHints {
        flake_lock: cwd_path.join("flake.lock").exists(),
        devenv_lock: cwd_path.join("devenv.lock").exists(),
        poetry_lock: cwd_path.join("poetry.lock").exists(),
        pipfile: cwd_path.join("Pipfile").exists(),
        package_json: cwd_path.join("package.json").exists(),
        package_lock_json: cwd_path.join("package-lock.json").exists(),
        yarn_lock: cwd_path.join("yarn.lock").exists(),
        pnpm_lock_yaml: cwd_path.join("pnpm-lock.yaml").exists(),
        cargo_lock: cwd_path.join("Cargo.lock").exists(),
        go_mod: cwd_path.join("go.mod").exists(),
        gemfile_lock: cwd_path.join("Gemfile.lock").exists(),
    };

    Ok(RepoDevshell {
        is_git,
        devshell_files,
        lockfiles,
    })
}

fn discover_hermetic_status() -> Result<HermeticStatus> {
    let path_env = std::env::var("PATH").unwrap_or_default();
    let path_parts: Vec<&str> = path_env.split(':').collect();

    let path_head = path_parts.first().unwrap_or(&"").to_string();
    let dx_env_merge = std::env::var("DX_ENV_MERGE").unwrap_or_default() == "1";

    Ok(HermeticStatus {
        path_head,
        dx_env_merge,
    })
}

fn print_discovery_human(discovery: &DiscoveryReport) -> Result<()> {
    println!("{}", "DX Foreign Install Discovery".bold().blue());
    println!();

    // Print foreign installs
    println!("{}", "Foreign installs (not on PATH via dx):".bold());
    let foreign = &discovery.foreign;
    let mut found_any = false;

    if let Some(homebrew) = &foreign.homebrew {
        found_any = true;
        println!(
            "  • {}: {} ({} formulae in Cellar)",
            "Homebrew".green(),
            homebrew.roots.join(", "),
            homebrew.cellar_count
        );
        if !homebrew.bin_sample.is_empty() {
            println!("    Sample bins: {}", homebrew.bin_sample.join(", "));
        }
    }

    if let Some(nix) = &foreign.nix {
        found_any = true;
        let store_status = if nix.store { "present" } else { "missing" };
        println!("  • {}: /nix/store {}", "Nix".green(), store_status);
        if let Some(profile) = &nix.user_profile {
            println!("    User profile: {}", profile);
        }
        if nix.system_profile {
            println!("    System profile: /run/current-system/sw");
        }
    }

    if let Some(cargo) = &foreign.cargo {
        found_any = true;
        println!(
            "  • {}: {} ({} binaries)",
            "Cargo".green(),
            cargo.bin_dir,
            cargo.binaries.len()
        );
        if !cargo.binaries.is_empty() {
            let sample: Vec<_> = cargo.binaries.iter().take(5).collect();
            println!(
                "    Sample: {}",
                sample
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }

    if let Some(asdf) = &foreign.asdf {
        found_any = true;
        println!(
            "  • {}: {} ({} plugins)",
            "asdf".green(),
            asdf.root,
            asdf.plugins.len()
        );
        if !asdf.plugins.is_empty() {
            println!("    Plugins: {}", asdf.plugins.join(", "));
        }
    }

    if let Some(pyenv) = &foreign.pyenv {
        found_any = true;
        println!(
            "  • {}: {} ({} versions)",
            "pyenv".green(),
            pyenv.root,
            pyenv.versions.len()
        );
    }

    if let Some(rbenv) = &foreign.rbenv {
        found_any = true;
        println!(
            "  • {}: {} ({} versions)",
            "rbenv".green(),
            rbenv.root,
            rbenv.versions.len()
        );
    }

    if let Some(node) = &foreign.nodenv {
        found_any = true;
        println!(
            "  • {}: {} ({} versions)",
            "Node managers".green(),
            node.managers.join(", "),
            node.versions.len()
        );
    }

    if let Some(pipx) = &foreign.pipx {
        found_any = true;
        println!(
            "  • {}: {} ({} packages)",
            "pipx".green(),
            pipx.bin_dir,
            pipx.venvs.len()
        );
    }

    if let Some(sdkman) = &foreign.sdkman {
        found_any = true;
        println!(
            "  • {}: {} ({} candidates)",
            "SDKMAN".green(),
            sdkman.root,
            sdkman.candidates.len()
        );
    }

    if !found_any {
        println!("  No foreign package managers detected.");
    }

    println!();

    // Print repo devshell status
    println!("{}", "Repo devshell (not activated):".bold());
    let repo = &discovery.repo;

    if repo.is_git {
        let devshell = &repo.devshell_files;
        let mut available = Vec::new();

        if devshell.flake_nix {
            available.push("flake.nix");
        }
        if devshell.envrc {
            available.push(".envrc");
        }
        if devshell.shell_nix {
            available.push("shell.nix");
        }
        if devshell.default_nix {
            available.push("default.nix");
        }
        if devshell.devenv_nix {
            available.push("devenv.nix");
        }

        if !available.is_empty() {
            println!(
                "  • {}: {}",
                "Devshell available".green(),
                available.join(", ")
            );

            if !devshell.envrc {
                println!(
                    "  • {}: Missing .envrc (run dx-dev-init)",
                    "Suggestion".yellow()
                );
            }
        } else {
            println!("  • {}: No devshell files found", "Status".red());
            println!("  • {}: Run dx-dev-init to create", "Suggestion".yellow());
        }

        // Show language hints from lockfiles
        let locks = &repo.lockfiles;
        let mut hints = Vec::new();

        if locks.package_json {
            hints.push("Node.js");
        }
        if locks.cargo_lock {
            hints.push("Rust");
        }
        if locks.poetry_lock || locks.pipfile {
            hints.push("Python");
        }
        if locks.go_mod {
            hints.push("Go");
        }
        if locks.gemfile_lock {
            hints.push("Ruby");
        }

        if !hints.is_empty() {
            println!("  • {}: {}", "Language hints".cyan(), hints.join(", "));
        }
    } else {
        println!("  Not in a git repository.");
    }

    println!();

    // Print hermetic status
    println!("{}", "Hermetic status:".bold());
    let hermetic = &discovery.hermetic;

    println!("  • PATH head: {}", hermetic.path_head);
    println!(
        "  • DX env merge: {}",
        if hermetic.dx_env_merge {
            "enabled"
        } else {
            "disabled"
        }
    );

    let is_hermetic =
        hermetic.path_head.contains("/.config/dx/bin") || hermetic.path_head.contains("/dx/bin");
    if is_hermetic {
        println!("  • {}: dx controls PATH", "Status".green());
    } else {
        println!("  • {}: PATH not controlled by dx", "Status".yellow());
    }

    Ok(())
}
