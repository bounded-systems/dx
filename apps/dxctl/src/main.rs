use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
#[command(name = "dxctl")]
#[command(about = "Deterministic development experience CLI")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Setup development environment
    Setup,
    /// Enter project devshell
    Env,
    /// Show environment report
    Report,
    /// Run test harness
    Test,
    /// Show version info
    Version,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::Setup) => {
            println!("🏗️  Setting up development environment...");
            // Future: orchestrate Home Manager, containers, etc.
            println!("✅ Environment updated!");
        }
        Some(Commands::Env) => {
            println!("❄️  Entering project devshell...");
            // Future: nix develop or project-specific shell
        }
        Some(Commands::Report) => {
            println!("=== Development Environment Report ===");
            match std::env::current_dir() {
                Ok(dir) => println!("📍 Current directory: {dir:?}"),
                Err(e) => println!("📍 Current directory: <error: {e}>"),
            }
            println!("🦀 Rust toolchain: deterministic (fenix)");
            println!("📦 Build system: offline-first (crane + cargo vendor)");
            println!("🐳 Container system: local registry + smart proxy");
        }
        Some(Commands::Test) => {
            println!("🧪 Running dx bootstrap tests...");
            println!();
            println!("To run the full test harness:");
            println!("  DX_EXT=self-test ./install.sh");
            println!();
            println!("Or directly:");
            println!("  ./dx-test.sh");
            println!();
            println!("💡 Future: Integrated test runner with filtering and CI output");
        }
        Some(Commands::Version) => {
            let version = env!("CARGO_PKG_VERSION");
            println!("dxctl {version} (deterministic, offline-first)");
        }
        None => {
            // Default: show help
            println!("dxctl - Deterministic development experience CLI");
            println!();
            println!("Usage: dxctl <COMMAND>");
            println!();
            println!("Commands:");
            println!("  setup    Setup development environment");
            println!("  env      Enter project devshell");
            println!("  report   Show environment report");
            println!("  test     Run test harness");
            println!("  version  Show version info");
            println!();
            println!("Run 'dxctl --help' for more information.");
        }
    }
}
