//! Core types and utilities for dx ecosystem
//!
//! This crate contains shared types, error handling, and core functionality.

use once_cell::sync::OnceCell;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env,
    path::PathBuf,
    process::exit,
};

#[allow(dead_code)]
static INDEX: OnceCell<FastShimIndex> = OnceCell::new();

#[derive(Debug, Serialize, Deserialize)]
struct FastShimIndex {
    /// Direct command name -> absolute path mapping for fastest lookup
    entries: HashMap<String, String>,
    /// Set of macOS essential commands that must use host paths
    macos_essential: HashSet<String>,
}

// Structures for parsing the full JSON command index (for fallback)
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct FullCommandIndex {
    commands: HashMap<String, CommandEntry>,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct CommandEntry {
    name: String,
    host_path: String,
    category: CommandCategory,
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum CommandCategory {
    SystemBaseline,
    NixPreferred,
    MacosEssential,
    OnDemandHost,
}

impl FullCommandIndex {
    /// Convert to FastShimIndex for performance
    #[allow(dead_code)]
    fn into_fast_shim_index(self) -> FastShimIndex {
        let mut entries = HashMap::new();
        let mut macos_essential = HashSet::new();

        for (name, entry) in self.commands {
            match entry.category {
                CommandCategory::SystemBaseline | CommandCategory::OnDemandHost => {
                    entries.insert(name, entry.host_path);
                }
                CommandCategory::MacosEssential => {
                    macos_essential.insert(name.clone());
                    entries.insert(name, entry.host_path);
                }
                CommandCategory::NixPreferred => {
                    // For now, fallback to host path - TODO: runtime Nix resolution
                    entries.insert(name, entry.host_path);
                }
            }
        }

        FastShimIndex {
            entries,
            macos_essential,
        }
    }
}

#[allow(dead_code)]
fn load_index() -> &'static FastShimIndex {
    INDEX.get_or_init(|| {
        // Canonical path: ${XDG_STATE_HOME:-~/.local/state}/dx/router/command-index.(bin|json)
        let idx_path = xdg_state("dx/router/command-index.bin")
            .or_else(|| xdg_state("dx/router/command-index.json"))
            .unwrap_or_else(|| {
                eprintln!("dx: command index missing; run `dx router index refresh`");
                exit(1);
            });

        let bytes = std::fs::read(&idx_path).unwrap_or_else(|e| {
            eprintln!("dx: failed to read index at {}: {}", idx_path.display(), e);
            exit(1);
        });

        // Try bincode first, then JSON fallback
        if idx_path.extension().and_then(|e| e.to_str()) == Some("bin") {
            bincode::deserialize(&bytes).unwrap_or_else(|e| {
                eprintln!("dx: failed to deserialize bincode index: {}", e);
                exit(1);
            })
        } else {
            // For JSON, we need to deserialize the full CommandIndex and convert it
            let full_index: FullCommandIndex = serde_json::from_slice(&bytes).unwrap_or_else(|e| {
                eprintln!("dx: failed to deserialize JSON index: {}", e);
                exit(1);
            });

            // Convert to FastShimIndex
            full_index.into_fast_shim_index()
        }
    })
}

#[allow(dead_code)]
fn xdg_state(rel: &str) -> Option<PathBuf> {
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("XDG_CACHE_HOME").map(PathBuf::from))
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/state")))?;
    Some(base.join(rel))
}

#[allow(dead_code)]
fn argv0() -> String {
    // When invoked via symlink, argv[0] is the routed command name
    env::args_os()
        .next()
        .and_then(|a| std::path::Path::new(&a).file_name().map(|n| n.to_owned()))
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}

#[allow(dead_code)]
fn fail(msg: &str) -> ! {
    eprintln!("dx: {}", msg);
    exit(1);
}

/// Common error types for dx
pub mod errors;

/// SARIF output support
pub mod sarif;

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
    fn exec(&self) -> Result<DxExit, Box<dyn std::error::Error>>;
}

#[allow(dead_code)]
fn exec_to(target: &str, args: &[String]) -> ! {
    use std::process::Command;

    // Use std::process::Command for cross-platform compatibility
    // On Unix, this will typically use execve internally for efficiency
    let status = Command::new(target)
        .args(args)
        .status()
        .unwrap_or_else(|e| {
            eprintln!("dx: failed to execute {}: {}", target, e);
            exit(126);
        });

    exit(status.code().unwrap_or(127));
}
