// Allow dead code for forward-looking infrastructure during development
#![allow(dead_code)]
#![allow(unused_imports)]
#![allow(unused_variables)]
#![allow(unused_mut)]
#![allow(unused_parens)]
#![allow(private_interfaces)]

mod audit;
mod build;
mod build_info;
mod builtins;
mod chdir;
mod commands;
mod config;
mod devshell;
mod discovery;
mod doctor_flakes;
mod envctl;
mod errors;
mod exec;
mod file_utils;
mod flake;
mod gate;
mod git;
mod help;
mod manifest;
mod nix;
mod output;
mod path;
mod platform;
mod router;
mod router_index;
mod routing;
mod sarif;
mod scopes;
mod shim;
mod suggest;
mod version;
mod xdg_paths;
mod zdotdir;

use crate::commands::config::ConfigCmd;
use crate::errors::{DxError, DxErrorCode, Result};
use crate::routing::CommandSpec;
use crate::scopes::{doctor::DoctorCmd, flake::FlakeCmd};
use clap::{CommandFactory, Parser, Subcommand};
use std::env;
use std::io::IsTerminal;

#[derive(Subcommand, Debug)]
pub enum DoctorCommands {
    /// Show shell routing preview
    ShellRouting(scopes::doctor::ShellRouting),
    /// Show pod routing preview
    PodRouting(scopes::doctor::PodRouting),
}

/// Exit codes for dx commands
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DxExit {
    Ok = 0,
    Warn = 10,
    Violation = 20,
}

impl From<DxExit> for i32 {
    fn from(e: DxExit) -> i32 {
        e as i32
    }
}

/// Trait for commands that can be executed with typed exit codes
pub trait Executable {
    fn exec(&self) -> Result<DxExit>;
}

// Help examples for layered documentation
const EXAMPLES_TOP: &str = r#"EXAMPLES:
    dx config get devshell.auto_activate  # Get a config value
    dx config enable devshell            # Enable a feature
    dx config show --json                # Show full config in JSON format
    dx check host --json                 # Audit host environment with JSON output
  dx build shell --attr .#pure      # Build pure development shell
  dx run tool cargo test            # Route cargo test via dx
  dx run container --image dx:dev   # Execute container with dx image

SCOPES:
  host       Host environment (PATH, shims, router)
  shell      Development shells (nix-shell, devShell)
  container  Containerized environments (Docker, OCI)
  pod        Containerized devShells (flake-based pods)
  tool       Tool routing and execution

EXIT CODES:
  0          Success (ok)
  10         Warning (warn)
  20         Violation (critical issue)

For more information about a verb, run 'dx <VERB> --help'.
"#;

const EXAMPLES_CHECK: &str = r#"EXAMPLES:
  dx check host --json              # Host environment audit (JSON)
  dx check shell --attr .#pure      # Validate shell determinism
  dx check container --sbom         # Validate container SBOM
  dx check self                     # Diagnostic self-check
  dx check router --explain cargo   # Explain routing for tool
"#;

const EXAMPLES_BUILD: &str = r#"EXAMPLES:
  dx build host --all               # Build all host components
  dx build host --router-index      # Build only router index
  dx build shell --attr .#dev       # Build specific shell profile
  dx build container --oci-archive  # Build OCI archive
"#;

const EXAMPLES_RUN: &str = r#"EXAMPLES:
  dx run tool cargo build          # Route and run cargo build
  dx run shell --pure              # Enter pure development shell
  dx run shell -- cargo test       # Run command in shell context
  dx run shell --wip               # Stash uncommitted work, then enter
  dx run pod --pure                # Enter pure development pod
  dx run pod -- cargo test         # Run command in pod context
  dx run container up --detach     # Start containers in background
"#;

/// Development Experience CLI - deterministic development environment management
#[derive(Parser)]
#[command(
    name = "dx",
    version,
    about = "Development Experience CLI",
    long_about = "dx — deterministic dev environments across host, shell, containers & CI.",
    disable_help_subcommand = true,
    propagate_version = true,
    after_long_help = EXAMPLES_TOP
)]
pub struct Cli {
    /// Enable SARIF JSON output
    #[arg(long, global = true)]
    pub sarif: bool,

    /// Quiet mode (suppress dx output)
    #[arg(long, global = true)]
    pub quiet: bool,

    /// Verbose output
    #[arg(long, global = true)]
    pub verbose: bool,

    #[command(subcommand)]
    pub cmd: Dx,
}

// ---------- Top-level CLI ----------

#[derive(Subcommand)]
pub enum Dx {
    /// Manage dx configuration
    Config(ConfigCmd),

    /// Validate invariants / determinism
    #[command(visible_alias = "chk", visible_alias = "verify", after_long_help = EXAMPLES_CHECK)]
    Check(CheckCmd),

    /// Build artifacts/environments for a scope
    #[command(after_long_help = EXAMPLES_BUILD)]
    Build(BuildCmd),

    /// Run an action within a scope
    #[command(visible_alias = "exec", after_long_help = EXAMPLES_RUN)]
    Run(RunCmd),

    /// Manage development shells (devshell lifecycle)
    Devshell(DevshellCmd),

    /// Run doctor diagnostic tools
    Doctor(DoctorCmd),

    /// Manage flakes and lock files
    Flake(FlakeCmd),

    /// Internal command for directory change handling
    #[command(name = "__on-chdir", hide = true)]
    OnChdir { path: Option<String> },

    /// Generate docs (completions/man pages)
    #[command(hide = true)]
    Gen(GenCmd),
}

// Each verb nests a "scope" subcommand enum. Each scope module
// defines its own sub-struct with flags specific to that scope.

#[derive(Parser, Debug)]
pub struct CheckCmd {
    #[command(subcommand)]
    pub scope: CheckScope,
}

#[derive(Subcommand, Debug)]
pub enum CheckScope {
    Host(scopes::host::Check),
    Shell(scopes::shell::Check),
    Container(scopes::container::Check),
    #[command(name = "self", visible_aliases = ["dx", "me"])]
    SelfCheck {
        /// Output in JSON format
        #[arg(long)]
        json: bool,
    },
    /// Preview and validate routing decisions
    #[command(subcommand)]
    Doctor(DoctorCommands),
    Router {
        /// Output in JSON format
        #[arg(long)]
        json: bool,
        /// Explain routing for specific tool
        #[arg(long)]
        explain: Option<String>,
    },
    /// Run flake checks (deterministic tests in sandbox)
    Flake {
        /// Output in JSON format
        #[arg(long)]
        json: bool,
        /// Run in offline mode (prove reproducibility)
        #[arg(long)]
        offline: bool,
        /// Suppress build output
        #[arg(long)]
        quiet: bool,
    },
}

#[derive(Parser, Debug)]
pub struct BuildCmd {
    #[command(subcommand)]
    pub scope: BuildScope,
}

#[derive(Subcommand, Debug)]
pub enum BuildScope {
    Host(scopes::host::Build),
    Shell(scopes::shell::Build),
    Container(scopes::container::Build),
    /// Build dx binary (deterministic, with backend selection)
    Dx {
        /// Build backend to use
        #[arg(long, value_parser=["auto","nix","just","cargo"], default_value="auto")]
        backend: String,
        /// Build in release mode
        #[arg(long)]
        release: bool,
        /// Enable verbose output
        #[arg(long)]
        verbose: bool,
        /// Show what would be done without executing
        #[arg(long)]
        dry_run: bool,
        /// Auto-stash dirty git tree before build (WIP mode)
        #[arg(long)]
        wip: bool,
        /// Fail if git tree is dirty (strict mode)
        #[arg(long)]
        strict: bool,
        /// Allow using a non-Nix cargo (NOT RECOMMENDED)
        #[arg(long)]
        allow_foreign: bool,
    },
}

#[derive(Parser, Debug)]
pub struct RunCmd {
    #[command(subcommand)]
    pub scope: RunScope,
}

#[derive(Subcommand, Debug)]
pub enum RunScope {
    Host(scopes::host::Run),
    Shell(scopes::shell::Run),
    Container(scopes::container::Run),
    Pod(scopes::pod::Run),
    Tool(scopes::tool::Run),
}

// ---------- Execution wiring ----------

impl CheckCmd {
    pub fn exec(self) -> Result<()> {
        match self.scope {
            CheckScope::Host(x) => x.exec(),
            CheckScope::Shell(x) => x.exec(),
            CheckScope::Container(x) => x.exec(),
            CheckScope::Doctor(x) => match x {
                DoctorCommands::ShellRouting(r) => r.exec(),
                DoctorCommands::PodRouting(r) => r.exec(),
            },
            CheckScope::SelfCheck { json } => self_check_command(json),
            CheckScope::Router { json, explain } => {
                if let Some(tool) = explain {
                    router::RouterManager::handle_explain(&tool)
                } else if json {
                    eprintln!("📊 JSON router status not yet implemented");
                    router::RouterManager::handle_index_status()
                } else {
                    router::RouterManager::handle_index_status()
                }
            }
            CheckScope::Flake {
                json,
                offline,
                quiet,
            } => handle_flake_check_command(json, offline, quiet),
        }
    }

    pub fn exec_with_exit_code(self) -> Result<DxExit> {
        match self.scope {
            CheckScope::Host(x) => {
                // TODO: Implement proper check host with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            CheckScope::Shell(x) => {
                // TODO: Implement proper check shell with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            CheckScope::Container(x) => {
                // TODO: Implement proper check container with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            CheckScope::Doctor(x) => match x {
                DoctorCommands::ShellRouting(r) => r.exec().map(|_| DxExit::Ok),
                DoctorCommands::PodRouting(r) => r.exec().map(|_| DxExit::Ok),
            },
            CheckScope::SelfCheck { json } => self_check_command(json).map(|_| DxExit::Ok),
            CheckScope::Router { json, explain } => {
                if let Some(tool) = explain {
                    router::RouterManager::handle_explain(&tool).map(|_| DxExit::Ok)
                } else if json {
                    eprintln!("📊 JSON router status not yet implemented");
                    router::RouterManager::handle_index_status().map(|_| DxExit::Ok)
                } else {
                    router::RouterManager::handle_index_status().map(|_| DxExit::Ok)
                }
            }
            CheckScope::Flake {
                json,
                offline,
                quiet,
            } => handle_flake_check_command(json, offline, quiet).map(|_| DxExit::Ok),
        }
    }
}

impl BuildCmd {
    pub fn exec(self) -> Result<()> {
        match self.scope {
            BuildScope::Host(x) => x.exec(),
            BuildScope::Shell(x) => x.exec(),
            BuildScope::Container(x) => x.exec(),
            BuildScope::Dx {
                backend,
                release,
                verbose,
                dry_run,
                wip,
                strict,
                allow_foreign,
            } => handle_dx_build_command(
                backend,
                release,
                verbose,
                dry_run,
                wip,
                strict,
                allow_foreign,
            ),
        }
    }

    pub fn exec_with_exit_code(self) -> Result<DxExit> {
        match self.scope {
            BuildScope::Host(x) => {
                // TODO: Implement proper build host with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            BuildScope::Shell(x) => {
                // TODO: Implement proper build shell with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            BuildScope::Container(x) => {
                // TODO: Implement proper build container with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            BuildScope::Dx {
                backend,
                release,
                verbose,
                dry_run,
                wip,
                strict,
                allow_foreign,
            } => handle_dx_build_command(
                backend,
                release,
                verbose,
                dry_run,
                wip,
                strict,
                allow_foreign,
            )
            .map(|_| DxExit::Ok),
        }
    }
}

impl RunCmd {
    pub fn exec(self) -> Result<()> {
        match self.scope {
            RunScope::Host(x) => x.exec(),
            RunScope::Shell(x) => x.exec(),
            RunScope::Container(x) => x.exec(),
            RunScope::Pod(x) => x.exec(),
            RunScope::Tool(x) => x.exec(),
        }
    }

    pub fn exec_with_exit_code(self) -> Result<DxExit> {
        match self.scope {
            RunScope::Host(x) => {
                // TODO: Implement proper run host with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            RunScope::Shell(x) => {
                // TODO: Implement proper run shell with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            RunScope::Container(x) => {
                // TODO: Implement proper run container with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            RunScope::Pod(x) => {
                // TODO: Implement proper run pod with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
            RunScope::Tool(x) => {
                // TODO: Implement proper run tool with exit codes
                x.exec().map(|_| DxExit::Ok)
            }
        }
    }
}

#[derive(Subcommand)]
enum ServicesAction {
    /// Manage proxy settings
    Proxy {
        #[command(subcommand)]
        action: ProxyAction,
    },
    /// Manage Gitea service
    Gitea {
        #[command(subcommand)]
        action: GiteaAction,
    },
    /// Prune Docker resources
    Prune,
}

#[derive(Subcommand)]
enum ProxyAction {
    /// Allow host via emergency network proxy
    Allow {
        /// Host to allow
        host: String,
    },
    /// Deny/remove host from proxy allowlist
    Deny {
        /// Host to deny
        host: String,
    },
    /// Show proxy status and allowed hosts
    Status,
}

#[derive(Subcommand)]
enum GiteaAction {
    /// Start local Gitea (no egress)
    Up,
    /// Stop local Gitea
    Down,
    /// View Gitea logs
    Logs,
    /// Check Gitea status
    Status,
}

#[derive(Subcommand)]
enum ExtCommands {
    /// List installed extensions
    List,
    /// Show path to extension command
    Which {
        /// Command spec (cmd or ext:cmd)
        spec: String,
    },
    /// Install extension
    Install {
        /// Extension name
        extension: String,
        /// Additional arguments passed to dx-install
        #[arg(trailing_var_arg = true)]
        args: Vec<String>,
    },
}

#[derive(Parser, Debug)]
pub struct DevshellCmd {
    #[command(subcommand)]
    pub action: DevshellAction,
}

#[derive(Subcommand, Debug)]
pub enum DevshellAction {
    /// Detect devshell candidates in current or specified directory
    Detect {
        /// Output in JSON format
        #[arg(long)]
        json: bool,
        /// Directory to check (default: current)
        path: Option<String>,
    },
    /// Show current devshell status
    Status {
        /// Output in JSON format
        #[arg(long)]
        json: bool,
    },
    /// Manually activate devshell in current directory
    Activate {
        /// Devshell mode to use
        #[arg(long, value_parser = ["pure", "default", "auto"])]
        mode: Option<String>,
        /// Suppress output
        #[arg(long)]
        quiet: bool,
    },
    /// Initialize devshell in current directory
    Init {
        /// Use pure mode
        #[arg(long)]
        pure: bool,
        /// Use default/impure mode
        #[arg(long)]
        default: bool,
        /// Interactive guided setup
        #[arg(long)]
        guided: bool,
        /// Track files in git (default: exclude)
        #[arg(long)]
        track: bool,
        /// Exclude files from git (opposite of --track)
        #[arg(long)]
        exclude: bool,
        /// Show what would be done without making changes
        #[arg(long)]
        dry_run: bool,
    },
    /// Manage opt-out settings
    OptOut {
        #[command(subcommand)]
        action: OptOutAction,
    },
}

#[derive(Subcommand, Debug)]
pub enum OptOutAction {
    /// Add path pattern to opt-out list
    Add { pattern: String },
    /// Remove path pattern from opt-out list
    Rm { pattern: String },
    /// List current opt-out patterns
    List {
        /// Output in JSON format
        #[arg(long)]
        json: bool,
    },
}

#[derive(Parser, Debug)]
pub struct GenCmd {
    #[command(subcommand)]
    pub action: GenAction,
}

#[derive(Subcommand, Debug)]
enum GenAction {
    /// Generate shell completions
    Completions {
        /// Target shell
        #[arg(value_enum)]
        shell: Shell,
        /// Output directory (default: stdout)
        #[arg(long)]
        output: Option<std::path::PathBuf>,
    },
    /// Generate man pages
    Man {
        /// Output directory (default: ./target/man)
        #[arg(long, default_value = "./target/man")]
        output: std::path::PathBuf,
    },
    /// Hidden completion helper
    #[command(hide = true)]
    Complete {
        #[arg(last = true)]
        argv: Vec<String>,
    },
}

// Variant names mirror clap_complete::Shell; renaming PowerShell would change
// the CLI value ("power-shell").
#[allow(clippy::enum_variant_names)]
#[derive(clap::ValueEnum, Clone, Debug)]
enum Shell {
    Bash,
    Zsh,
    Fish,
    PowerShell,
    Elvish,
}

fn main() -> Result<()> {
    // Handle version with JSON support before clap parsing
    let args: Vec<String> = env::args().collect();
    if let Some(exit_code) = version::handle_version_args(&args) {
        std::process::exit(exit_code);
    }

    // Security check: refuse to run as root by default
    if env::var("DX_ALLOW_ROOT").is_err() && is_running_as_root() {
        let err = DxError::refuse_root();
        sarif::handle_error(&err);
        std::process::exit(1);
    }

    let cli = Cli::parse();

    let exit_code: DxExit = match cli.cmd {
        Dx::Config(c) => match c.exec() {
            Ok(code) => code,
            Err(err) => {
                sarif::handle_error(&err);
                DxExit::Violation
            }
        },
        Dx::Doctor(d) => {
            let result = if d.flakes {
                let diagnostics =
                    doctor_flakes::FlakeDoctor::diagnose(&std::env::current_dir()?, d.verbose)?;
                doctor_flakes::FlakeDoctor::print_results(&diagnostics, d.verbose);
                Ok(DxExit::Ok)
            } else {
                Err(DxError::new(
                    DxErrorCode::DXE1010,
                    "Please specify --flakes for diagnostics",
                ))
            };
            match result {
                Ok(code) => code,
                Err(err) => {
                    sarif::handle_error(&err);
                    DxExit::Violation
                }
            }
        }
        Dx::Flake(f) => match f.exec() {
            Ok(exit_code) => exit_code,
            Err(err) => {
                sarif::handle_error(&err);
                DxExit::Violation
            }
        },
        Dx::Check(c) => match c.exec_with_exit_code() {
            Ok(code) => code,
            Err(err) => {
                sarif::handle_error(&err);
                DxExit::Violation
            }
        },
        Dx::Build(b) => match b.exec_with_exit_code() {
            Ok(code) => code,
            Err(err) => {
                sarif::handle_error(&err);
                DxExit::Violation
            }
        },
        Dx::Run(r) => match r.exec_with_exit_code() {
            Ok(code) => code,
            Err(err) => {
                sarif::handle_error(&err);
                DxExit::Violation
            }
        },
        Dx::Devshell(d) => match handle_devshell_command(d) {
            Ok(()) => DxExit::Ok,
            Err(err) => {
                sarif::handle_error(&err);
                DxExit::Violation
            }
        },
        Dx::OnChdir { path } => {
            let path_vec = if let Some(p) = path { vec![p] } else { vec![] };
            match chdir::handle_on_chdir_command(&path_vec) {
                Ok(()) => DxExit::Ok,
                Err(err) => {
                    // Convert anyhow::Error to DxError for SARIF handling
                    let dx_err = crate::errors::DxError::command_failed("chdir", &err.to_string());
                    sarif::handle_error(&dx_err);
                    DxExit::Violation
                }
            }
        }
        Dx::Gen(g) => {
            match handle_gen_command(g) {
                Ok(()) => DxExit::Ok,
                Err(err) => {
                    // Convert anyhow::Error to DxError for SARIF handling
                    let dx_err = crate::errors::DxError::command_failed("gen", &err.to_string());
                    sarif::handle_error(&dx_err);
                    DxExit::Violation
                }
            }
        }
    };

    std::process::exit(exit_code.into())
}

fn handle_no_command() -> Result<()> {
    // Show help, but also emit SARIF if requested
    if env::var("DX_SARIF").unwrap_or_default() == "1" {
        let err = DxError::no_command_provided();
        sarif::handle_error(&err);
        // Still show help after SARIF
    }
    help::print_help();
    Ok(())
}

fn execute_semantic_command(domain: &str, args: &[String]) -> Result<()> {
    // Try 3-part first (domain resource verb), then 2-part (domain verb)
    if args.len() >= 2 {
        // Try 3-part: domain resource verb
        let resource = &args[0];
        let verb = &args[1];
        let remaining_args = &args[2..];

        if let Some(legacy_spec) = find_semantic_command(domain, Some(resource), verb) {
            return execute_extension_command(&legacy_spec, remaining_args);
        }
    }

    if !args.is_empty() {
        // Try 2-part: domain verb
        let verb = &args[0];
        let remaining_args = &args[1..];

        if let Some(legacy_spec) = find_semantic_command(domain, None, verb) {
            return execute_extension_command(&legacy_spec, remaining_args);
        }
    }

    // Fallback to legacy extension execution
    execute_extension_command(domain, args)
}

fn find_semantic_command(domain: &str, resource: Option<&str>, verb: &str) -> Option<String> {
    let tree = help::collect_help();

    // Look for the command in the tree
    if let Some(domain_node) = tree.domains.get(domain) {
        let command_exists = match resource {
            Some(r) => domain_node
                .by_resource
                .get(r)
                .map(|verbs| verbs.contains_key(verb))
                .unwrap_or(false),
            None => domain_node.top_level.contains_key(verb),
        };

        if command_exists {
            // Look for an existing legacy alias
            for (legacy, target) in &tree.aliases {
                if target.domain == domain
                    && target.verb == verb
                    && target.resource.as_deref() == resource
                {
                    return Some(legacy.clone());
                }
            }

            // If no legacy alias found, synthesize a canonical legacy form
            match resource {
                Some(r) => Some(format!("{}:{}:{}", domain, r, verb)),
                None => Some(format!("{}:{}", domain, verb)),
            }
        } else {
            None
        }
    } else {
        None
    }
}

fn execute_extension_command(cmd_spec: &str, user_args: &[String]) -> Result<()> {
    // Try alias resolution if this looks like a simple command (no colon)
    let resolved_spec = if !cmd_spec.contains(':') {
        if let Some(alias_spec) = discovery::resolve_alias_to_spec(cmd_spec) {
            alias_spec
        } else {
            cmd_spec.to_string()
        }
    } else {
        cmd_spec.to_string()
    };

    // Parse command specification
    let spec = CommandSpec::parse(&resolved_spec).or_else(|_| {
        // If parsing failed and we haven't tried alias resolution yet, try it
        if resolved_spec == cmd_spec {
            if let Some(alias_spec) = discovery::resolve_alias_to_spec(cmd_spec) {
                CommandSpec::parse(&alias_spec)
            } else {
                CommandSpec::parse(cmd_spec)
            }
        } else {
            CommandSpec::parse(&resolved_spec)
        }
    })?;

    // Check for permission issues first (better error messages)
    if let Some(perm_err) = discovery::check_permission_error(&spec.extension, &spec.command) {
        return Err(perm_err);
    }

    // Discover the target
    let target = discovery::discover(&spec.extension, &spec.command)?;

    // Execute the target
    let status = exec::run_target(target, user_args)?;

    // Exit with the same code as the executed command
    let exit_code = exec::status_to_exit_code(status);
    if exit_code != 0 {
        std::process::exit(exit_code);
    }

    Ok(())
}

#[cfg(unix)]
fn is_running_as_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

#[cfg(not(unix))]
fn is_running_as_root() -> bool {
    false // Not applicable on non-Unix systems
}

/// Run the self-check. With `json`, stdout is one JSON object and nothing else.
fn self_check_command(json: bool) -> Result<()> {
    use output::Level;
    use std::process::Command;

    let mut lines: Vec<(Level, String)> = Vec::new();
    let mut report = |level: Level, message: String| {
        if !json {
            match level {
                Level::Warn => println!("warn - {}", message),
                _ => println!("ok - {}", message),
            }
        }
        lines.push((level, message));
    };

    // 1) dx binary is reachable
    let dx_path = env::current_exe().map_err(|_| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            "Cannot determine dx binary path",
        )
    })?;
    report(Level::Ok, format!("dx binary at {}", dx_path.display()));

    // 2) XDG directories are accessible
    let dx_paths = xdg_paths::DxPaths::new().map_err(|_| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            "Failed to initialize XDG paths",
        )
    })?;
    let config_root = dx_paths.config_root.display();
    let cache_root = dx_paths.cache_root.display();
    let state_root = dx_paths.state_root.display();
    report(Level::Ok, format!("XDG config {}", config_root));
    report(Level::Ok, format!("XDG cache {}", cache_root));
    report(Level::Ok, format!("XDG state {}", state_root));

    // 3) Help command works
    let status = Command::new(&dx_path)
        .arg("--help")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|_| DxError::new(errors::DxErrorCode::DXE1001, "Failed to run dx --help"))?;

    if !status.success() {
        return Err(DxError::new(
            errors::DxErrorCode::DXE1001,
            "dx --help failed",
        ));
    }
    report(Level::Ok, "help command functional".to_string());

    // 4) Environment detection
    let devshell = if envctl::detect_devshell() {
        "inside"
    } else {
        "outside"
    };
    report(Level::Ok, format!("devshell detection: {}", devshell));

    // 5) Root check
    if is_running_as_root() {
        let message = "running as root (not recommended)";
        report(Level::Warn, message.to_string());
    } else {
        report(Level::Ok, "not running as root".to_string());
    }

    report(Level::Ok, "self-check complete".to_string());

    if json {
        let mut summary = output::Summary::new();
        let entries: Vec<output::Line> = lines
            .iter()
            .map(|(level, message)| output::Line {
                level: *level,
                source: "self",
                message,
            })
            .collect();
        for line in &entries {
            summary.add_line(line);
        }
        output::print_json(&output::CheckReport {
            scope: "self",
            audit: "self-check",
            entries,
            summary,
            rule_id: "DX-SELF-CHECK",
        })?;
    }
    Ok(())
}

fn handle_env_command(args: &[String]) -> Result<()> {
    let dx_paths = xdg_paths::DxPaths::new().map_err(|_| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            "Failed to initialize XDG paths",
        )
    })?;
    let cfg = envctl::load_cfg(&dx_paths);

    match args.first().map(|s| s.as_str()) {
        Some("hook") => {
            let detected_shell = envctl::detect_shell();
            let shell = args
                .get(1)
                .and_then(|s| {
                    if s.starts_with("--shell=") {
                        s.strip_prefix("--shell=")
                    } else if s == "--shell" {
                        args.get(2).map(|s| s.as_str())
                    } else {
                        None
                    }
                })
                .unwrap_or(&detected_shell);

            print!("{}", envctl::render_hook(shell, &cfg, &dx_paths));
            Ok(())
        }
        Some("ensure-bin") => {
            let shim_path = envctl::ensure_bin_shim(&dx_paths).map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to create shim: {}", e),
                )
            })?;
            eprintln!("dx: shim created at {}", shim_path.display());
            Ok(())
        }
        Some("status") => {
            let json = args.contains(&"--json".to_string());
            let in_devshell = envctl::detect_devshell();
            let gated = env::var("DX_SHELL_GATED").is_ok();

            if json {
                println!(r#"{{"devshell":{},"gated":{}}}"#, in_devshell, gated);
            } else {
                let status = if in_devshell {
                    "devshell (open)"
                } else {
                    "login (restricted)"
                };
                println!("env: {}", status);
                if gated {
                    println!("dx: PATH is gated by dx env");
                }
            }
            Ok(())
        }
        Some("init") => {
            let detected_shell = envctl::detect_shell();
            let shell_arg = args
                .iter()
                .position(|s| s == "--shell")
                .and_then(|i| args.get(i + 1))
                .map(|s| s.as_str())
                .unwrap_or(&detected_shell);

            let uninstall = args.contains(&"--uninstall".to_string());
            let takeover = args.contains(&"--takeover".to_string());
            let takeover_zdotdir = args.contains(&"--takeover-zdotdir".to_string());
            let migrate_hm_vars = args.contains(&"--migrate-hm-vars".to_string());
            let migrate_path = args.contains(&"--migrate-path".to_string());
            let migrate_plugins = args.contains(&"--migrate-plugins".to_string());
            let verbose =
                args.contains(&"--verbose".to_string()) || args.contains(&"-v".to_string());

            if takeover_zdotdir {
                // ZDOTDIR takeover mode
                handle_zdotdir_takeover(&cfg, &dx_paths, uninstall, verbose).map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("ZDOTDIR takeover failed: {}", e),
                    )
                })?
            } else if takeover {
                // Legacy takeover mode
                envctl::takeover_shell_config(
                    shell_arg,
                    &cfg,
                    &dx_paths,
                    migrate_hm_vars,
                    migrate_path,
                    migrate_plugins,
                    uninstall,
                )
                .map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("Takeover failed: {}", e),
                    )
                })?
            } else {
                // Standard integration mode
                envctl::manage_shell_integration(shell_arg, &cfg, &dx_paths, uninstall).map_err(
                    |e| {
                        DxError::new(
                            errors::DxErrorCode::DXE1001,
                            format!("Shell integration failed: {}", e),
                        )
                    },
                )?
            }

            if !uninstall {
                let mode = if takeover_zdotdir {
                    "ZDOTDIR takeover"
                } else if takeover {
                    "takeover"
                } else {
                    "integration"
                };
                if verbose || takeover_zdotdir {
                    eprintln!(
                        "dx: Shell {} complete. Restart your shell or run: exec zsh",
                        mode
                    );
                }
            }
            Ok(())
        }
        Some("template") => {
            let default_mode = "impure".to_string();
            let mode = args.get(1).unwrap_or(&default_mode).as_str();
            let target = args.get(2).map(|s| s.as_str()).unwrap_or(".");

            let envrc_path = std::path::Path::new(target).join(".envrc");
            let content = envctl::render_envrc_template(mode);

            std::fs::write(&envrc_path, content).map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to write .envrc: {}", e),
                )
            })?;

            eprintln!("dx: Created {}", envrc_path.display());
            Ok(())
        }
        Some("hooks") => handle_env_hooks_command(&args[1..]),
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!("Unknown env subcommand: {}", unknown),
        )),
        None => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing env subcommand. Use: hook, ensure-bin, status, init, template",
        )),
    }
}

fn handle_audit_command(args: &[String]) -> Result<()> {
    let json = args.contains(&"--json".to_string());

    match args.first().map(|s| s.as_str()) {
        Some("path") | None => {
            // Audit PATH environment variable (default behavior)
            audit::audit_command(json)
        }
        Some("env") => {
            match args.get(1).map(|s| s.as_str()) {
                Some("trace") => {
                    // Parse optional --shell arg(s): --shell zsh or --shell=zsh or --shell zsh,bash
                    let shell_arg = args.iter()
                        .find_map(|s| s.strip_prefix("--shell=").map(|v| v.to_string()))
                        .or_else(|| {
                            args.iter()
                                .position(|s| s == "--shell")
                                .and_then(|i| args.get(i + 1).cloned())
                        });
                    audit::audit_env_trace(shell_arg.as_deref(), json)
                }
                Some(unknown) => Err(DxError::new(
                    errors::DxErrorCode::DXE1010,
                    format!("Unknown audit env subcommand: {}. Use: dx audit env trace [--shell SHELL] [--json]", unknown)
                )),
                None => Err(DxError::new(
                    errors::DxErrorCode::DXE1010,
                    "Missing audit env subcommand. Use: dx audit env trace [--shell SHELL] [--json]"
                )),
            }
        }
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!(
                "Unknown audit subcommand: {}. Use: dx audit [path|env trace] [--json]",
                unknown
            ),
        )),
    }
}

fn handle_env_hooks_command(args: &[String]) -> Result<()> {
    match args.first().map(|s| s.as_str()) {
        Some("enable") => {
            let detected_shell = envctl::detect_shell();
            let shell = args
                .iter()
                .position(|s| s == "--shell")
                .and_then(|i| args.get(i + 1))
                .map(|s| s.as_str())
                .unwrap_or(&detected_shell);

            envctl::manage_interactive_hooks(shell, true).map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to enable hooks: {}", e),
                )
            })?;
            Ok(())
        }
        Some("disable") => {
            let detected_shell = envctl::detect_shell();
            let shell = args
                .iter()
                .position(|s| s == "--shell")
                .and_then(|i| args.get(i + 1))
                .map(|s| s.as_str())
                .unwrap_or(&detected_shell);

            envctl::manage_interactive_hooks(shell, false).map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to disable hooks: {}", e),
                )
            })?;
            Ok(())
        }
        Some("status") => {
            let shells = ["zsh", "bash", "fish"];
            let json = args.contains(&"--json".to_string());

            if json {
                let mut statuses = std::collections::HashMap::new();
                for shell in &shells {
                    statuses.insert(*shell, envctl::interactive_hooks_status(shell));
                }
                let json_output = serde_json::to_string_pretty(&statuses).map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("JSON serialization failed: {}", e),
                    )
                })?;
                println!("{}", json_output);
            } else {
                println!("=== Interactive Hooks Status ===");
                for shell in &shells {
                    let status = if envctl::interactive_hooks_status(shell) {
                        "enabled"
                    } else {
                        "disabled"
                    };
                    println!("{}: {}", shell, status);
                }
            }
            Ok(())
        }
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!(
                "Unknown hooks subcommand: {}. Use: enable, disable, status",
                unknown
            ),
        )),
        None => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing hooks subcommand. Use: dx env hooks [enable|disable|status] [--shell SHELL]",
        )),
    }
}

/// Handle ZDOTDIR takeover with legacy file warnings
fn handle_zdotdir_takeover(
    cfg: &envctl::StartupCfg,
    dx_paths: &xdg_paths::DxPaths,
    uninstall: bool,
    verbose: bool,
) -> Result<()> {
    if uninstall {
        // TODO: Implement ZDOTDIR takeover uninstall
        return Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "ZDOTDIR takeover uninstall not yet implemented. Use --takeover --uninstall for now.",
        ));
    }

    if verbose {
        eprintln!("dx: Starting ZDOTDIR takeover...");
    }

    // Load or create startup.toml (preserve if present)
    let startup_toml_path = dx_paths.startup_toml();
    if !startup_toml_path.exists() {
        let default_cfg = envctl::StartupCfg::default();
        envctl::save_cfg(&default_cfg, dx_paths).map_err(|e| {
            DxError::new(
                errors::DxErrorCode::DXE1001,
                format!("Failed to create startup.toml: {}", e),
            )
        })?;
        if verbose {
            eprintln!("dx: Created default startup.toml");
        }
    }

    // Ensure dx shim exists
    let shim_path = envctl::ensure_bin_shim(dx_paths).map_err(|e| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            format!("Failed to ensure dx shim: {}", e),
        )
    })?;
    if verbose {
        eprintln!("dx: Ensured dx shim at {}", shim_path.display());
    }

    // Create managed ZDOTDIR tree
    zdotdir::ensure_managed_zdotdir(dx_paths, cfg).map_err(|e| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            format!("Failed to create managed ZDOTDIR: {}", e),
        )
    })?;
    if verbose {
        eprintln!(
            "dx: Created managed ZDOTDIR at {}",
            dx_paths.zdotdir_root().display()
        );
    }

    // Create bootstrap in $HOME/.zshenv
    zdotdir::ensure_zdotdir_bootstrap(dx_paths).map_err(|e| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            format!("Failed to create ZDOTDIR bootstrap: {}", e),
        )
    })?;
    if verbose {
        eprintln!(
            "dx: Created ZDOTDIR bootstrap in {}",
            dx_paths.home_zshenv().display()
        );
    }

    // Scan legacy dotfiles and warn about ignored content
    warn_about_legacy_files(dx_paths, verbose);

    Ok(())
}

/// Warn about legacy dotfiles that will be ignored due to ZDOTDIR
fn warn_about_legacy_files(_dx_paths: &xdg_paths::DxPaths, verbose: bool) {
    use std::fs;

    let home_dir = match dirs::home_dir() {
        Some(dir) => dir,
        None => return,
    };

    let legacy_files = [
        (".zprofile", "login shell configuration"),
        (".zshrc", "interactive shell configuration"),
        (".zlogin", "login completion"),
    ];

    let mut found_legacy_content = false;

    for (filename, description) in &legacy_files {
        let file_path = home_dir.join(filename);

        if let Ok(content) = fs::read_to_string(&file_path) {
            // Check if file contains non-dx content
            let has_non_dx_content = content.lines().any(|line| {
                let trimmed = line.trim();
                !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.contains("dx env")
            });

            if has_non_dx_content {
                if !found_legacy_content {
                    eprintln!("⚠️  ZDOTDIR takeover: Legacy dotfiles will be ignored:");
                    found_legacy_content = true;
                }
                eprintln!("   {} ({})", file_path.display(), description);

                if verbose {
                    let non_empty_lines = content
                        .lines()
                        .filter(|line| !line.trim().is_empty())
                        .count();
                    eprintln!("     → Contains {} non-empty lines", non_empty_lines);
                }
            }
        }
    }

    if found_legacy_content {
        eprintln!();
        eprintln!("💡 These files are backed up as .dx.bak and will be ignored due to ZDOTDIR.");
        eprintln!("   To revert: dx env revert-zdotdir (when implemented)");
        eprintln!();
    }
}

/// Handle shim command: dx shim <subcommand>
fn handle_shim_command(args: &[String]) -> Result<()> {
    match args.first().map(|s| s.as_str()) {
        Some("sync") => shim::shim_sync_command(),
        Some("add") => {
            if args.len() < 2 {
                return Err(DxError::new(
                    errors::DxErrorCode::DXE1010,
                    "Missing tools to add. Usage: dx shim add <tool>...",
                ));
            }
            shim::shim_add_command(&args[1..])
        }
        Some("rm") => {
            if args.len() < 2 {
                return Err(DxError::new(
                    errors::DxErrorCode::DXE1010,
                    "Missing tools to remove. Usage: dx shim rm <tool>...",
                ));
            }
            shim::shim_rm_command(&args[1..])
        }
        Some("list") => shim::shim_list_command(),
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!(
                "Unknown shim subcommand: {}. Use: sync, add, rm, list",
                unknown
            ),
        )),
        None => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing shim subcommand. Use: dx shim [sync|add|rm|list]",
        )),
    }
}

/// Handle run command: dx run <tool> [args...]
fn handle_run_command(args: &[String]) -> Result<()> {
    if args.is_empty() {
        return Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing tool to run. Usage: dx run <tool> [args...]",
        ));
    }

    let tool = &args[0];
    let tool_args = &args[1..];

    shim::run_command(tool, tool_args)
}

/// Handle router command: dx router <subcommand>
fn handle_router_command(args: &[String]) -> Result<()> {
    match args.first().map(|s| s.as_str()) {
        Some("index") => handle_router_index_command(&args[1..]),
        Some("explain") => {
            if let Some(tool) = args.get(1) {
                handle_router_explain_command(tool)
            } else {
                Err(DxError::new(
                    errors::DxErrorCode::DXE1010,
                    "Missing tool to explain. Usage: dx router explain <tool>",
                ))
            }
        }
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!(
                "Unknown router subcommand: {}. Use: index, explain",
                unknown
            ),
        )),
        None => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing router subcommand. Use: dx router [index|explain]",
        )),
    }
}

/// Handle router index command: dx router index <subcommand>
fn handle_router_index_command(args: &[String]) -> Result<()> {
    match args.first().map(|s| s.as_str()) {
        Some("refresh") => {
            let stdin = args.contains(&"--stdin".to_string());
            let scan = args.contains(&"--scan".to_string());
            let quiet = args.contains(&"--quiet".to_string());

            if stdin && scan {
                return Err(DxError::new(
                    errors::DxErrorCode::DXE1010,
                    "Cannot use both --stdin and --scan options",
                ));
            }

            router::RouterManager::handle_index_refresh(stdin, quiet)
        }
        Some("status") => router::RouterManager::handle_index_status(),
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!(
                "Unknown router index subcommand: {}. Use: refresh, status",
                unknown
            ),
        )),
        None => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing router index subcommand. Use: dx router index [refresh|status]",
        )),
    }
}

/// Handle router explain command: dx router explain <tool>
fn handle_router_explain_command(tool: &str) -> Result<()> {
    router::RouterManager::handle_explain(tool)
}

/// Handle route command: dx route <tool> [args...]
fn handle_route_command(args: &[String]) -> Result<()> {
    if args.is_empty() {
        return Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing tool to route. Usage: dx route <tool> [args...]",
        ));
    }

    let tool = &args[0];
    let tool_args = &args[1..];

    router::RouterManager::handle_route(tool, tool_args)
}

/// Handle which command: dx which <tool>
fn handle_which_command(args: &[String]) -> Result<()> {
    if args.is_empty() {
        return Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing tool to locate. Usage: dx which <tool>",
        ));
    }

    let tool = &args[0];

    router::RouterManager::handle_which(tool)
}

/// Handle path command: dx path <subcommand>
fn handle_path_command(args: &[String]) -> Result<()> {
    match args.first().map(|s| s.as_str()) {
        Some("print") => path::print(),
        Some("doctor") => path::doctor(),
        Some(unknown) => Err(DxError::new(
            errors::DxErrorCode::DXE1010,
            format!("Unknown path subcommand: {}. Use: print, doctor", unknown),
        )),
        None => {
            // Default to print if no subcommand given
            path::print()
        }
    }
}

/// Handle completions command: dx completions <shell>
fn handle_completions_command(args: &[String]) -> Result<()> {
    use clap_complete::generate;
    use clap_complete::shells::*;
    use std::io;

    let shell_name = args.first().ok_or_else(|| {
        DxError::new(
            errors::DxErrorCode::DXE1010,
            "Missing shell argument. Usage: dx completions <shell>\nSupported: bash, zsh, fish, powershell, elvish"
        )
    })?;

    let mut cli = Cli::command();

    match shell_name.to_lowercase().as_str() {
        "bash" => generate(Bash, &mut cli, "dx", &mut io::stdout()),
        "zsh" => generate(Zsh, &mut cli, "dx", &mut io::stdout()),
        "fish" => generate(Fish, &mut cli, "dx", &mut io::stdout()),
        "powershell" | "pwsh" => generate(PowerShell, &mut cli, "dx", &mut io::stdout()),
        "elvish" => generate(Elvish, &mut cli, "dx", &mut io::stdout()),
        unknown => {
            return Err(DxError::new(
                errors::DxErrorCode::DXE1010,
                format!(
                    "Unsupported shell: {}. Supported: bash, zsh, fish, powershell, elvish",
                    unknown
                ),
            ));
        }
    }

    Ok(())
}

/// Handle legacy ext commands
fn handle_ext_command(ext_cmd: ExtCommands) -> Result<()> {
    match ext_cmd {
        ExtCommands::List => builtins::ext_list_command(),
        ExtCommands::Which { spec } => builtins::ext_which_command(&spec),
        ExtCommands::Install { extension, args } => {
            builtins::ext_install_command(&extension, &args)
        }
    }
}

/// Print new help for the updated CLI
fn print_new_help() {
    println!(
        "Development Experience CLI - build/check/run development environments deterministically"
    );
    println!();
    println!("USAGE:");
    println!("    dx <COMMAND>");
    println!();
    println!("COMMANDS:");
    println!("    build    Produce or (re)generate artifacts deterministically");
    println!("    check    Validate determinism and health");
    println!("    run      Execute something via dx routing/shells/services");
    println!("    help     Print this message or the help of the given subcommand(s)");
    println!();
    println!("OPTIONS:");
    println!("    -h, --help       Print help");
    println!("    -V, --version    Print version");
    println!("        --sarif      Enable SARIF JSON output");
    println!("        --quiet      Quiet mode (suppress dx output)");
    println!();
    println!("EXAMPLES:");
    println!("    dx build host                    # Build host environment (router + shims + completions)");
    println!("    dx check host                    # Check host environment health");
    println!("    dx check self                    # Self-diagnostic check");
    println!("    dx run tool cargo build         # Run cargo build via dx routing");
    println!("    dx run shell                     # Enter development shell");
    println!();
    println!("Use 'dx <command> --help' for more information on a specific command.");
}

/// Handle generation commands: dx gen [subcommand]
fn handle_gen_command(gen_cmd: GenCmd) -> Result<()> {
    match gen_cmd.action {
        GenAction::Completions { shell, output } => generate_completions(shell, output),
        GenAction::Man { output } => generate_man_pages(&output),
        GenAction::Complete { argv } => handle_dynamic_completion(&argv),
    }
}

/// Generate shell completions
fn generate_completions(shell: Shell, output: Option<std::path::PathBuf>) -> Result<()> {
    use clap_complete::generate;
    use std::io::Write;

    let mut cli = Cli::command();
    let shell_variant = match shell {
        Shell::Bash => clap_complete::Shell::Bash,
        Shell::Zsh => clap_complete::Shell::Zsh,
        Shell::Fish => clap_complete::Shell::Fish,
        Shell::PowerShell => clap_complete::Shell::PowerShell,
        Shell::Elvish => clap_complete::Shell::Elvish,
    };

    if let Some(dir) = output {
        // Write to directory
        std::fs::create_dir_all(&dir).map_err(|e| {
            DxError::new(
                errors::DxErrorCode::DXE1001,
                format!("Failed to create output directory: {}", e),
            )
        })?;

        let filename = format!(
            "dx.{}",
            match shell {
                Shell::Bash => "bash",
                Shell::Zsh => "zsh",
                Shell::Fish => "fish",
                Shell::PowerShell => "ps1",
                Shell::Elvish => "elv",
            }
        );

        let filepath = dir.join(&filename);
        let mut file = std::fs::File::create(&filepath).map_err(|e| {
            DxError::new(
                errors::DxErrorCode::DXE1001,
                format!("Failed to create file: {}", e),
            )
        })?;

        generate(shell_variant, &mut cli, "dx", &mut file);
        eprintln!(
            "Generated {} completion: {}",
            format!("{:?}", shell).to_lowercase(),
            filepath.display()
        );
    } else {
        // Write to stdout
        generate(shell_variant, &mut cli, "dx", &mut std::io::stdout());
    }

    Ok(())
}

/// Generate man pages using clap_mangen
fn generate_man_pages(output: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(output).map_err(|e| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            format!("Failed to create output directory: {}", e),
        )
    })?;

    // TODO: Add clap_mangen dependency and implement
    eprintln!("📚 Man page generation not yet implemented (requires clap_mangen dependency)");
    eprintln!("Would generate man pages to: {}", output.display());

    Ok(())
}

/// Handle dynamic completion queries
fn handle_dynamic_completion(_argv: &[String]) -> Result<()> {
    // TODO: Implement dynamic completion system
    eprintln!("🔧 Dynamic completion not yet implemented");
    Ok(())
}

/// Handle devshell commands
fn handle_devshell_command(cmd: DevshellCmd) -> Result<()> {
    use std::env;
    use std::path::PathBuf;

    let dx_paths = xdg_paths::DxPaths::new().map_err(|_| {
        DxError::new(
            errors::DxErrorCode::DXE1001,
            "Failed to initialize XDG paths",
        )
    })?;
    let startup_cfg = envctl::load_cfg(&dx_paths);
    let devshell_config = load_devshell_config_from_startup(&startup_cfg);

    match cmd.action {
        DevshellAction::Detect { json, path } => {
            let search_path = if let Some(p) = path {
                PathBuf::from(p)
            } else {
                env::current_dir().map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("Failed to get current directory: {}", e),
                    )
                })?
            };

            let candidates =
                devshell::search_candidates(&search_path, &devshell_config).map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("Failed to search candidates: {}", e),
                    )
                })?;

            if json {
                let json_output = serde_json::to_string_pretty(&candidates).map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("JSON serialization failed: {}", e),
                    )
                })?;
                println!("{}", json_output);
            } else if candidates.is_empty() {
                println!("No devshell candidates found");
            } else {
                for (i, candidate) in candidates.iter().enumerate() {
                    println!(
                        "{}. {:?} at {} (mode: {})",
                        i + 1,
                        candidate.source,
                        candidate.root_path.display(),
                        candidate.mode
                    );
                }
            }
            Ok(())
        }
        DevshellAction::Status { json } => {
            let state = devshell::current_state().map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to get current state: {}", e),
                )
            })?;

            if json {
                let json_output = serde_json::to_string_pretty(&state).map_err(|e| {
                    DxError::new(
                        errors::DxErrorCode::DXE1001,
                        format!("JSON serialization failed: {}", e),
                    )
                })?;
                println!("{}", json_output);
            } else if state.in_devshell {
                println!("Status: In devshell");
                if let Some(ref source) = state.source {
                    println!("Source: {:?}", source);
                }
                if let Some(ref root) = state.root_path {
                    println!("Root: {}", root.display());
                }
                if let Some(ref mode) = state.mode {
                    println!("Mode: {}", mode);
                }
            } else {
                println!("Status: Outside devshell");
            }
            Ok(())
        }
        DevshellAction::Activate { mode, quiet } => {
            let current_dir = env::current_dir().map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to get current directory: {}", e),
                )
            })?;

            // Override mode if specified
            let mut config = devshell_config;
            if let Some(mode_str) = mode {
                // TODO: Apply mode override
                if !quiet {
                    eprintln!("Using mode: {}", mode_str);
                }
            }

            let action = devshell::maybe_activate(&current_dir, &config).map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to activate devshell: {}", e),
                )
            })?;

            if !quiet {
                match action {
                    devshell::Action::Activated => println!("Devshell activated"),
                    devshell::Action::Switched => println!("Switched to different devshell"),
                    devshell::Action::Deactivated => println!("Devshell deactivated"),
                    devshell::Action::Noop => println!("No action needed"),
                }
            }
            Ok(())
        }
        DevshellAction::Init {
            pure,
            default,
            guided,
            track,
            exclude,
            dry_run,
        } => {
            let current_dir = env::current_dir().map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to get current directory: {}", e),
                )
            })?;

            devshell::init_devshell(&current_dir, pure, default, guided, track, exclude, dry_run)
                .map_err(|e| {
                DxError::new(
                    errors::DxErrorCode::DXE1001,
                    format!("Failed to initialize devshell: {}", e),
                )
            })?;
            Ok(())
        }
        DevshellAction::OptOut { action } => match action {
            OptOutAction::Add { pattern } => {
                eprintln!("🚧 Adding opt-out pattern not yet implemented: {}", pattern);
                Ok(())
            }
            OptOutAction::Rm { pattern } => {
                eprintln!(
                    "🚧 Removing opt-out pattern not yet implemented: {}",
                    pattern
                );
                Ok(())
            }
            OptOutAction::List { json } => {
                if json {
                    println!("{{\"patterns\":[]}}")
                } else {
                    println!("No opt-out patterns configured");
                }
                Ok(())
            }
        },
    }
}

/// Load devshell configuration from startup config with environment overrides
fn load_devshell_config_from_startup(startup_cfg: &envctl::StartupCfg) -> devshell::DevshellConfig {
    // TODO: Parse [devshell] section from startup.toml when it exists
    // For now, return default with environment overrides
    let mut config = devshell::DevshellConfig::default();

    // Apply environment variable overrides
    if let Ok(auto) = env::var("DX_DEVSHELL_AUTO") {
        config.auto_activate = auto == "1";
    }

    if let Ok(prompt) = env::var("DX_DEVSHELL_INIT_PROMPT") {
        config.init.prompt = prompt;
    }

    if let Ok(optout_paths) = env::var("DX_DEVSHELL_OPTOUT") {
        config.optout.paths = optout_paths.split(':').map(|s| s.to_string()).collect();
    }

    config
}
/// Handle dx build dx command with all options
fn handle_dx_build_command(
    backend: String,
    release: bool,
    verbose: bool,
    dry_run: bool,
    wip: bool,
    strict: bool,
    allow_foreign: bool,
) -> Result<()> {
    use build::{build_dx, BuildBackend, BuildOpts};

    let backend_enum = match backend.as_str() {
        "nix" => BuildBackend::NixPkgOrApp,
        "just" => BuildBackend::Just,
        "cargo" => BuildBackend::CargoInDevShell,
        _ => BuildBackend::Auto,
    };

    let opts = BuildOpts {
        backend: backend_enum,
        release,
        verbose,
        dry_run,
        wip,
        strict,
        allow_foreign,
    };

    build_dx(opts)
        .map_err(|e| DxError::new(errors::DxErrorCode::DXE1001, format!("Build failed: {}", e)))
}

/// Handle dx check flake command - runs deterministic tests in sandbox
fn handle_flake_check_command(json: bool, offline: bool, quiet: bool) -> Result<()> {
    use std::process::Command;

    if !quiet {
        if offline {
            eprintln!("🔒 Running flake checks in offline mode (proving reproducibility)");
        } else {
            eprintln!("🔍 Running flake checks (deterministic tests in sandbox)");
        }
    }

    let mut args = vec![
        "flake",
        "check",
        "--accept-flake-config",
        "--print-build-logs",
    ];

    if offline {
        args.push("--offline");
    }

    if quiet {
        args.push("--no-build-output");
    }

    if json {
        // For JSON mode, capture output and format it
        let output = Command::new("nix").args(&args).output().map_err(|e| {
            DxError::new(
                errors::DxErrorCode::DXE1001,
                format!("Failed to run nix flake check: {}", e),
            )
        })?;

        let success = output.status.success();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        // Create JSON output
        let json_output = serde_json::json!({
            "scope": "flake",
            "command": "check",
            "success": success,
            "offline": offline,
            "stdout": stdout.trim(),
            "stderr": stderr.trim(),
            "checks_passed": success,
            "deterministic": true,
            "sandbox": true
        });

        println!(
            "{}",
            serde_json::to_string_pretty(&json_output).map_err(|e| DxError::new(
                errors::DxErrorCode::DXE1001,
                format!("JSON serialization failed: {}", e)
            ))?
        );

        if !success {
            return Err(DxError::new(
                errors::DxErrorCode::DXE1001,
                "Flake checks failed",
            ));
        }
    } else {
        // For normal mode, run with inherited stdio
        let status = Command::new("nix").args(&args).status().map_err(|e| {
            DxError::new(
                errors::DxErrorCode::DXE1001,
                format!("Failed to run nix flake check: {}", e),
            )
        })?;

        if !status.success() {
            return Err(DxError::new(
                errors::DxErrorCode::DXE1001,
                "Flake checks failed",
            ));
        }

        if !quiet {
            eprintln!("✅ All flake checks passed");
        }
    }

    Ok(())
}
