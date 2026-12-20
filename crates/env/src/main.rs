use clap::{Parser, ValueEnum};
use std::env;

#[derive(Parser)]
#[command(name = "dx-env")]
#[command(about = "Fast compiled environment helper for dx PATH gating")]
struct Cli {
    /// Output format for different shells
    #[arg(long, value_enum, default_value = "sh")]
    emit: ShellFormat,
}

#[derive(Clone, ValueEnum)]
enum ShellFormat {
    /// POSIX shell (works for bash/zsh/ash/dash)
    Sh,
    /// Bash specific syntax
    Bash,
    /// Zsh specific syntax  
    Zsh,
    /// Fish shell syntax
    Fish,
    /// Nushell syntax
    Nu,
    /// PowerShell syntax
    Pwsh,
}

/// Check if we're inside a Nix devshell
fn is_devshell() -> bool {
    env::var_os("IN_NIX_SHELL").is_some()
        || env::var_os("NIX_DEVSHELL").is_some()
        || env::var_os("DX_IN_DEV").is_some()
}

fn emit_for_shell(format: &ShellFormat, _home: &str, dx_bin: &str) {
    match format {
        ShellFormat::Sh | ShellFormat::Bash | ShellFormat::Zsh => {
            println!("export DX_SHELL_GATED=1");
            println!("export PATH=\"{dx_bin}:/bin:/sbin\"");
            println!("export ZPATH=\"{dx_bin}:/bin:/sbin\"");

            // Purge common leakers
            println!("unset NIX_PROFILES");
            println!("unset NIX_SSL_CERT_FILE");
            println!("unset __ETC_PROFILE_NIX_SOURCED");
            println!("unset HOMEBREW_PREFIX HOMEBREW_CELLAR HOMEBREW_REPOSITORY HOMEBREW_NO_ANALYTICS HOMEBREW_SHELLENV_PREFIX HOMEBREW_BREW_FILE");

            // Normalize XDG_DATA_DIRS
            println!("export XDG_DATA_DIRS=\"/usr/local/share:/usr/share\"");
        }
        ShellFormat::Fish => {
            println!("set -gx DX_SHELL_GATED 1");
            println!("set -gx PATH {dx_bin} /bin /sbin");
            println!("set -gx ZPATH {dx_bin} /bin /sbin");

            // Purge common leakers
            println!("set -e NIX_PROFILES");
            println!("set -e NIX_SSL_CERT_FILE");
            println!("set -e __ETC_PROFILE_NIX_SOURCED");
            println!("set -e HOMEBREW_PREFIX HOMEBREW_CELLAR HOMEBREW_REPOSITORY HOMEBREW_NO_ANALYTICS HOMEBREW_SHELLENV_PREFIX HOMEBREW_BREW_FILE");

            // Normalize XDG_DATA_DIRS
            println!("set -gx XDG_DATA_DIRS /usr/local/share /usr/share");
        }
        ShellFormat::Nu => {
            println!("$env.DX_SHELL_GATED = \"1\"");
            println!("$env.PATH = ([\"{dx_bin}\", \"/bin\", \"/sbin\"] | str join \":\")");
            println!("$env.ZPATH = ([\"{dx_bin}\", \"/bin\", \"/sbin\"] | str join \":\")");

            // Purge common leakers
            println!("$env.NIX_PROFILES = null");
            println!("$env.NIX_SSL_CERT_FILE = null");
            println!("$env.__ETC_PROFILE_NIX_SOURCED = null");
            println!("$env.HOMEBREW_PREFIX = null; $env.HOMEBREW_CELLAR = null; $env.HOMEBREW_REPOSITORY = null");
            println!("$env.HOMEBREW_NO_ANALYTICS = null; $env.HOMEBREW_SHELLENV_PREFIX = null; $env.HOMEBREW_BREW_FILE = null");

            // Normalize XDG_DATA_DIRS
            println!("$env.XDG_DATA_DIRS = \"/usr/local/share:/usr/share\"");
        }
        ShellFormat::Pwsh => {
            println!("$env:DX_SHELL_GATED = \"1\"");
            println!("$env:PATH = \"{dx_bin};C:\\Windows\\System32;C:\\Windows\"");

            // Purge common leakers (PowerShell style)
            println!("Remove-Variable -Name NIX_PROFILES -ErrorAction SilentlyContinue");
            println!("Remove-Variable -Name NIX_SSL_CERT_FILE -ErrorAction SilentlyContinue");
            println!("Remove-Variable -Name HOMEBREW_PREFIX -ErrorAction SilentlyContinue");
        }
    }
}

fn main() {
    let cli = Cli::parse();

    // If inside a devshell, do nothing (let Nix own env).
    if is_devshell() && env::var_os("DX_LOGIN_REASSERT").is_none() {
        return;
    }

    // Deterministic gated baseline
    let home = env::var("HOME").unwrap_or_else(|_| "~".into());
    let dx_bin = format!("{home}/.config/dx/bin");

    emit_for_shell(&cli.emit, &home, &dx_bin);
}
