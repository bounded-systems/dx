use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use colored::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use time::{format_description, OffsetDateTime};

#[derive(Parser)]
#[command(name = "dx-provenance")]
#[command(about = "Supply chain metadata and audit trails for dx dotfiles deployment")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Enable verbose output
    #[arg(long, global = true)]
    verbose: bool,

    /// Output format
    #[arg(long, global = true, value_enum, default_value = "human")]
    format: OutputFormat,
}

#[derive(clap::ValueEnum, Clone)]
enum OutputFormat {
    Human,
    Json,
}

#[derive(Subcommand)]
enum Commands {
    /// Record current deployment provenance
    Record {
        /// Optional message describing this deployment
        #[arg(long)]
        message: Option<String>,
    },
    /// Show current provenance information
    Show,
    /// Verify integrity of provenance chain
    Verify {
        /// Exit with error code if verification fails
        #[arg(long)]
        strict: bool,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProvenanceRecord {
    pub version: String,
    pub timestamp: String,
    pub message: Option<String>,
    pub deployment: DeploymentInfo,
    pub system: SystemInfo,
    pub git: GitInfo,
    pub environment: EnvironmentInfo,
    pub foreign_installs: ForeignInstallsSummary,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ForeignInstallsSummary {
    pub homebrew: Option<String>,
    pub nix: Option<String>,
    pub cargo: Option<String>,
    pub asdf: Option<String>,
    pub pyenv: Option<String>,
    pub rbenv: Option<String>,
    pub node_managers: Vec<String>,
    pub pipx: Option<String>,
    pub sdkman: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct DeploymentInfo {
    pub dx_bootstrap_version: Option<String>,
    pub dx_env_version: Option<String>,
    pub repo_path: String,
    pub user: String,
    pub trigger: String, // "manual", "home-manager", "ci"
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SystemInfo {
    pub hostname: String,
    pub os: String,
    pub arch: String,
    pub kernel: String,
    pub zsh_version: Option<String>,
    pub zsh_path: Option<String>,
    pub shell: Option<String>,
    pub zdotdir: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GitInfo {
    pub commit_sha: String,
    pub branch: Option<String>,
    pub is_dirty: bool,
    pub author_name: Option<String>,
    pub author_email: Option<String>,
    pub commit_message: Option<String>,
    pub commit_timestamp: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct EnvironmentInfo {
    pub path_controlled: bool,
    pub zdotdir_managed: bool,
    pub home_manager_active: bool,
    pub nix_shell_active: bool,
    pub direnv_quiet: bool,
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Record { message } => {
            record_provenance(message, cli.verbose)?;
            if !matches!(cli.format, OutputFormat::Json) {
                println!("{}", "✓ Provenance recorded successfully".green());
            }
        }
        Commands::Show => {
            show_provenance(cli.format, cli.verbose)?;
        }
        Commands::Verify { strict } => {
            let result = verify_provenance(cli.verbose)?;
            if !result && strict {
                std::process::exit(1);
            }
        }
    }

    Ok(())
}

fn record_provenance(message: Option<String>, verbose: bool) -> Result<()> {
    if verbose {
        println!("Recording provenance information...");
    }

    let provenance_dir = get_provenance_dir()?;
    fs::create_dir_all(&provenance_dir).with_context(|| {
        format!(
            "Failed to create provenance directory: {}",
            provenance_dir.display()
        )
    })?;

    let record = collect_provenance_data(message, verbose)?;

    let provenance_file = provenance_dir.join("dotfiles.json");
    let json =
        serde_json::to_string_pretty(&record).context("Failed to serialize provenance record")?;

    fs::write(&provenance_file, json).with_context(|| {
        format!(
            "Failed to write provenance file: {}",
            provenance_file.display()
        )
    })?;

    if verbose {
        println!("Provenance recorded at: {}", provenance_file.display());
    }

    Ok(())
}

fn show_provenance(format: OutputFormat, verbose: bool) -> Result<()> {
    let provenance_file = get_provenance_dir()?.join("dotfiles.json");

    if !provenance_file.exists() {
        match format {
            OutputFormat::Human => {
                println!("No provenance record found. Run 'dx-provenance record' first.")
            }
            OutputFormat::Json => println!("{{\"error\": \"no_provenance_record\"}}"),
        }
        return Ok(());
    }

    let content = fs::read_to_string(&provenance_file).context("Failed to read provenance file")?;

    let record: ProvenanceRecord =
        serde_json::from_str(&content).context("Failed to parse provenance record")?;

    match format {
        OutputFormat::Human => print_human_format(&record, verbose)?,
        OutputFormat::Json => println!("{}", content),
    }

    Ok(())
}

fn verify_provenance(verbose: bool) -> Result<bool> {
    if verbose {
        println!("Verifying provenance integrity...");
    }

    let provenance_file = get_provenance_dir()?.join("dotfiles.json");

    if !provenance_file.exists() {
        println!("{}", "⚠ No provenance record found".yellow());
        return Ok(false);
    }

    let content = fs::read_to_string(&provenance_file).context("Failed to read provenance file")?;

    let record: ProvenanceRecord =
        serde_json::from_str(&content).context("Failed to parse provenance record")?;

    let mut issues = Vec::new();

    // Verify git state hasn't changed dramatically
    match collect_git_info(verbose) {
        Ok(current_git) => {
            if current_git.commit_sha != record.git.commit_sha {
                issues.push(format!(
                    "Git commit changed from {} to {}",
                    &record.git.commit_sha[..8],
                    &current_git.commit_sha[..8]
                ));
            }
            if current_git.is_dirty != record.git.is_dirty {
                issues.push(format!(
                    "Git dirty state changed from {} to {}",
                    record.git.is_dirty, current_git.is_dirty
                ));
            }
        }
        Err(error) => issues.push(format!("Git state could not be read: {error:#}")),
    }

    // Verify system integrity
    if let Ok(current_system) = collect_system_info(verbose) {
        if current_system.hostname != record.system.hostname {
            issues.push(format!(
                "Hostname changed from {} to {}",
                record.system.hostname, current_system.hostname
            ));
        }
        if current_system.zdotdir != record.system.zdotdir {
            issues.push(format!(
                "ZDOTDIR changed from {:?} to {:?}",
                record.system.zdotdir, current_system.zdotdir
            ));
        }
    }

    if issues.is_empty() {
        println!("{}", "✓ Provenance verification passed".green());
        Ok(true)
    } else {
        println!("{}", "✗ Provenance verification failed:".red());
        for issue in &issues {
            println!("  - {}", issue);
        }
        Ok(false)
    }
}

fn collect_provenance_data(message: Option<String>, verbose: bool) -> Result<ProvenanceRecord> {
    if verbose {
        println!("Collecting deployment information...");
    }

    let timestamp = {
        let now = OffsetDateTime::now_utc();
        let format = format_description::parse("[year]-[month]-[day]T[hour]:[minute]:[second]Z")
            .context("Failed to create timestamp format")?;
        now.format(&format).context("Failed to format timestamp")?
    };

    let deployment = collect_deployment_info(verbose)?;
    let system = collect_system_info(verbose)?;
    let git = collect_git_info(verbose)?;
    let environment = collect_environment_info(verbose)?;
    let foreign_installs = collect_foreign_installs_info(verbose)?;

    Ok(ProvenanceRecord {
        version: "1.0".to_string(),
        timestamp,
        message,
        deployment,
        system,
        git,
        environment,
        foreign_installs,
    })
}

fn collect_deployment_info(verbose: bool) -> Result<DeploymentInfo> {
    if verbose {
        println!("  Collecting deployment info...");
    }

    let repo_path = std::env::current_dir()
        .context("Failed to get current directory")?
        .to_string_lossy()
        .to_string();

    let user = std::env::var("USER").unwrap_or_else(|_| "unknown".to_string());

    let trigger = if std::env::var("GITHUB_ACTIONS").is_ok() {
        "ci".to_string()
    } else if std::env::var("HOME_MANAGER_ACTIVATION").is_ok() {
        "home-manager".to_string()
    } else {
        "manual".to_string()
    };

    // Try to get tool versions
    let dx_bootstrap_version = get_tool_version("dx-bootstrap");
    let dx_env_version = get_tool_version("dx-env");

    Ok(DeploymentInfo {
        dx_bootstrap_version,
        dx_env_version,
        repo_path,
        user,
        trigger,
    })
}

fn collect_system_info(verbose: bool) -> Result<SystemInfo> {
    if verbose {
        println!("  Collecting system info...");
    }

    let hostname = hostname::get()
        .context("Failed to get hostname")?
        .to_string_lossy()
        .to_string();

    let mut system = sysinfo::System::new_all();
    system.refresh_all();

    let os = format!(
        "{} {}",
        sysinfo::System::name().unwrap_or("Unknown".to_string()),
        sysinfo::System::os_version().unwrap_or("Unknown".to_string())
    );

    let arch = std::env::consts::ARCH.to_string();
    let kernel = sysinfo::System::kernel_version().unwrap_or("Unknown".to_string());

    let zsh_version = get_command_output("zsh", &["--version"]);
    let zsh_path = get_command_output("which", &["zsh"]);
    let shell = std::env::var("SHELL").ok();
    let zdotdir = std::env::var("ZDOTDIR").ok();

    Ok(SystemInfo {
        hostname,
        os,
        arch,
        kernel,
        zsh_version,
        zsh_path,
        shell,
        zdotdir,
    })
}

fn collect_git_info(verbose: bool) -> Result<GitInfo> {
    if verbose {
        println!("  Collecting git info...");
    }

    let repo = git2::Repository::discover(".").context("Not in a git repository")?;

    let head = repo.head().context("Failed to get HEAD")?;
    let commit_sha = head
        .target()
        .context("HEAD does not point to a commit")?
        .to_string();

    let branch = head.shorthand().map(|s| s.to_string());

    let commit = repo.find_commit(head.target().unwrap())?;
    let author = commit.author();
    let author_name = author.name().map(|s| s.to_string());
    let author_email = author.email().map(|s| s.to_string());
    let commit_message = commit.message().map(|s| s.to_string());
    let commit_timestamp = {
        let time = commit.time();
        let offset = time::UtcOffset::from_whole_seconds(time.offset_minutes() * 60)
            .unwrap_or(time::UtcOffset::UTC);
        let datetime = time::OffsetDateTime::from_unix_timestamp(time.seconds())
            .unwrap_or_else(|_| time::OffsetDateTime::now_utc())
            .to_offset(offset);
        let format = format_description::parse("[year]-[month]-[day]T[hour]:[minute]:[second]Z")
            .context("Failed to create timestamp format")?;
        Some(
            datetime
                .format(&format)
                .context("Failed to format timestamp")?,
        )
    };

    // Check if repository is dirty
    let statuses = repo.statuses(None)?;
    let is_dirty = !statuses.is_empty();

    Ok(GitInfo {
        commit_sha,
        branch,
        is_dirty,
        author_name,
        author_email,
        commit_message,
        commit_timestamp,
    })
}

fn collect_environment_info(verbose: bool) -> Result<EnvironmentInfo> {
    if verbose {
        println!("  Collecting environment info...");
    }

    let path_controlled = std::env::var("PATH")
        .map(|path| path.starts_with("/Users/bobby/.config/dx/bin:"))
        .unwrap_or(false);

    let zdotdir_managed = std::env::var("ZDOTDIR")
        .map(|zdotdir| zdotdir == "/Users/bobby/.config/dx/zdotdir")
        .unwrap_or(false);

    let home_manager_active =
        PathBuf::from("/Users/bobby/.local/state/nix/profiles/per-user").exists();
    let nix_shell_active =
        std::env::var("IN_NIX_SHELL").is_ok() || std::env::var("NIX_DEVSHELL").is_ok();

    let direnv_quiet = std::env::var("DIRENV_LOG_FORMAT")
        .map(|format| format.is_empty())
        .unwrap_or(false);

    Ok(EnvironmentInfo {
        path_controlled,
        zdotdir_managed,
        home_manager_active,
        nix_shell_active,
        direnv_quiet,
    })
}

fn collect_foreign_installs_info(verbose: bool) -> Result<ForeignInstallsSummary> {
    if verbose {
        println!("  Collecting foreign installs info...");
    }

    let home_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));

    // Check Homebrew
    let homebrew = if PathBuf::from("/opt/homebrew").exists()
        || PathBuf::from("/usr/local/Homebrew").exists()
    {
        Some("present".to_string())
    } else {
        None
    };

    // Check Nix
    let nix = if PathBuf::from("/nix/store").exists() || home_dir.join(".nix-profile").exists() {
        Some("present".to_string())
    } else {
        None
    };

    // Check Cargo
    let cargo = if home_dir.join(".cargo/bin").exists() {
        Some("present".to_string())
    } else {
        None
    };

    // Check asdf
    let asdf = if home_dir.join(".asdf").exists() {
        Some("present".to_string())
    } else {
        None
    };

    // Check pyenv
    let pyenv = if home_dir.join(".pyenv").exists() {
        Some("present".to_string())
    } else {
        None
    };

    // Check rbenv
    let rbenv = if home_dir.join(".rbenv").exists() {
        Some("present".to_string())
    } else {
        None
    };

    // Check Node managers
    let mut node_managers = Vec::new();
    if home_dir.join(".nodenv").exists() {
        node_managers.push("nodenv".to_string());
    }
    if home_dir.join(".nvm").exists() {
        node_managers.push("nvm".to_string());
    }

    // Check pipx
    let pipx = if home_dir.join(".local/pipx").exists() {
        Some("present".to_string())
    } else {
        None
    };

    // Check SDKMAN
    let sdkman = if home_dir.join(".sdkman").exists() {
        Some("present".to_string())
    } else {
        None
    };

    Ok(ForeignInstallsSummary {
        homebrew,
        nix,
        cargo,
        asdf,
        pyenv,
        rbenv,
        node_managers,
        pipx,
        sdkman,
    })
}

fn get_provenance_dir() -> Result<PathBuf> {
    let home_dir = dirs::home_dir().context("Failed to get home directory")?;
    Ok(home_dir.join(".config/dx/provenance"))
}

fn get_tool_version(tool: &str) -> Option<String> {
    get_command_output(tool, &["--version"])
}

fn get_command_output(cmd: &str, args: &[&str]) -> Option<String> {
    std::process::Command::new(cmd)
        .args(args)
        .output()
        .ok()
        .and_then(|output| {
            if output.status.success() {
                String::from_utf8(output.stdout).ok()
            } else {
                None
            }
        })
        .map(|s| s.trim().to_string())
}

fn print_human_format(record: &ProvenanceRecord, verbose: bool) -> Result<()> {
    println!("{}", "Dotfiles Provenance Record".bold().blue());
    println!("Version: {}", record.version);
    println!("Recorded: {}", record.timestamp);

    if let Some(message) = &record.message {
        println!("Message: {}", message);
    }
    println!();

    println!("{}", "Deployment Information".bold());
    println!("  Repository: {}", record.deployment.repo_path);
    println!("  User: {}", record.deployment.user);
    println!("  Trigger: {}", record.deployment.trigger);
    if let Some(version) = &record.deployment.dx_bootstrap_version {
        println!("  dx-bootstrap: {}", version);
    }
    if let Some(version) = &record.deployment.dx_env_version {
        println!("  dx-env: {}", version);
    }
    println!();

    println!("{}", "System Information".bold());
    println!("  Hostname: {}", record.system.hostname);
    println!("  OS: {}", record.system.os);
    println!("  Architecture: {}", record.system.arch);
    if verbose {
        println!("  Kernel: {}", record.system.kernel);
        if let Some(zsh) = &record.system.zsh_version {
            println!("  Zsh: {}", zsh);
        }
        if let Some(zdotdir) = &record.system.zdotdir {
            println!("  ZDOTDIR: {}", zdotdir);
        }
    }
    println!();

    println!("{}", "Git Information".bold());
    println!("  Commit: {}", &record.git.commit_sha[..12]);
    if let Some(branch) = &record.git.branch {
        println!("  Branch: {}", branch);
    }
    println!(
        "  Dirty: {}",
        if record.git.is_dirty {
            "Yes".red()
        } else {
            "No".green()
        }
    );
    if verbose {
        if let Some(author) = &record.git.author_name {
            println!("  Author: {}", author);
        }
        if let Some(message) = &record.git.commit_message {
            let first_line = message.lines().next().unwrap_or("");
            println!("  Message: {}", first_line);
        }
    }
    println!();

    println!("{}", "Environment Status".bold());
    println!(
        "  PATH controlled: {}",
        if record.environment.path_controlled {
            "Yes".green()
        } else {
            "No".red()
        }
    );
    println!(
        "  ZDOTDIR managed: {}",
        if record.environment.zdotdir_managed {
            "Yes".green()
        } else {
            "No".red()
        }
    );
    println!(
        "  Home Manager: {}",
        if record.environment.home_manager_active {
            "Active".green()
        } else {
            "Inactive".yellow()
        }
    );
    println!(
        "  Direnv quiet: {}",
        if record.environment.direnv_quiet {
            "Yes".green()
        } else {
            "No".yellow()
        }
    );
    if record.environment.nix_shell_active {
        println!("  Nix shell: {}", "Active".blue());
    }
    println!();

    // Foreign installs section
    println!("{}", "Foreign Package Managers".bold());
    let foreign = &record.foreign_installs;
    let mut any_found = false;

    if foreign.homebrew.is_some() {
        println!("  Homebrew: {}", "Present".green());
        any_found = true;
    }
    if foreign.nix.is_some() {
        println!("  Nix: {}", "Present".green());
        any_found = true;
    }
    if foreign.cargo.is_some() {
        println!("  Cargo: {}", "Present".green());
        any_found = true;
    }
    if foreign.asdf.is_some() {
        println!("  asdf: {}", "Present".green());
        any_found = true;
    }
    if foreign.pyenv.is_some() {
        println!("  pyenv: {}", "Present".green());
        any_found = true;
    }
    if foreign.rbenv.is_some() {
        println!("  rbenv: {}", "Present".green());
        any_found = true;
    }
    if !foreign.node_managers.is_empty() {
        println!(
            "  Node managers: {}",
            foreign.node_managers.join(", ").green()
        );
        any_found = true;
    }
    if foreign.pipx.is_some() {
        println!("  pipx: {}", "Present".green());
        any_found = true;
    }
    if foreign.sdkman.is_some() {
        println!("  SDKMAN: {}", "Present".green());
        any_found = true;
    }

    if !any_found {
        println!("  No foreign package managers detected");
    }

    Ok(())
}
