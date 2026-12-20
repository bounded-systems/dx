// Enhanced path classification for dx audit
// Reduces noise by properly categorizing different path types

use crate::errors::{DxError, DxErrorCode, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PathClassification {
    NixStore,   // /nix/store/* - good paths
    NixProfile, // ~/.nix-profile/*, /nix/var/nix/profiles/* - transitional
    HostPath,   // /usr/local/*, /opt/homebrew/* - impurities
    SystemPath, // /usr/sbin/*, /sbin/* - system paths
    SystemDev,  // /usr/libexec/*, /System/* - system dev tools
    TempPath,   // /tmp/*, /var/tmp/* - temporary paths
    UserLocal,  // ~/.local/*, ~/.cargo/bin/* - user local paths
    Unknown,    // Other paths
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditLevel {
    Info,  // Expected/good paths
    Warn,  // Transitional or potentially problematic
    Error, // Clear impurities that should be addressed
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathAuditResult {
    pub path: String,
    pub classification: PathClassification,
    pub level: AuditLevel,
}

impl PathClassification {
    pub fn level(&self) -> AuditLevel {
        match self {
            Self::NixStore | Self::TempPath => AuditLevel::Info,
            Self::NixProfile
            | Self::SystemPath
            | Self::SystemDev
            | Self::UserLocal
            | Self::Unknown => AuditLevel::Warn,
            Self::HostPath => AuditLevel::Error,
        }
    }

    pub fn description(&self) -> &'static str {
        match self {
            Self::NixStore => "nix-store",
            Self::NixProfile => "nix-profile",
            Self::HostPath => "host-path",
            Self::SystemPath => "system-path",
            Self::SystemDev => "system-dev",
            Self::TempPath => "temp-path",
            Self::UserLocal => "user-local",
            Self::Unknown => "unknown",
        }
    }
}

pub fn classify_path<P: AsRef<Path>>(path: P) -> PathClassification {
    let path_str = path.as_ref().to_string_lossy();
    let path_str = path_str.as_ref();

    // Nix store paths - considered good
    if path_str.starts_with("/nix/store/") {
        return PathClassification::NixStore;
    }

    // Profile paths - transitional
    if path_str.starts_with("/nix/var/nix/profiles/") {
        return PathClassification::NixProfile;
    }

    // Handle home directory expansion
    if let Ok(home) = std::env::var("HOME") {
        let home_nix_profile = format!("{}/.nix-profile/", home);
        if path_str.starts_with(&home_nix_profile) {
            return PathClassification::NixProfile;
        }
    }

    // Check for various nix profile patterns
    if path_str.contains("/nix-profiles/") || path_str.ends_with("/.nix-profile") {
        return PathClassification::NixProfile;
    }

    // Host paths - impurities
    if path_str.starts_with("/usr/local/")
        || path_str.starts_with("/opt/homebrew/")
        || path_str.starts_with("/opt/")
        || path_str.starts_with("/usr/bin/")
        || path_str.starts_with("/bin/")
    {
        return PathClassification::HostPath;
    }

    // System paths
    if path_str.starts_with("/usr/sbin/") || path_str.starts_with("/sbin/") {
        return PathClassification::SystemPath;
    }

    // System development tools
    if path_str.starts_with("/usr/libexec/") || path_str.starts_with("/System/") {
        return PathClassification::SystemDev;
    }

    // Temporary paths
    if path_str.starts_with("/tmp/")
        || path_str.starts_with("/var/tmp/")
        || path_str.starts_with("/run/")
    {
        return PathClassification::TempPath;
    }

    // User local paths
    if let Ok(home) = std::env::var("HOME") {
        let patterns = [
            format!("{}/.local/", home),
            format!("{}/.cargo/bin/", home),
            format!("{}/.npm/bin/", home),
        ];

        for pattern in &patterns {
            if path_str.starts_with(pattern) {
                return PathClassification::UserLocal;
            }
        }
    }

    // Default to unknown
    PathClassification::Unknown
}

pub fn audit_path_env() -> Vec<PathAuditResult> {
    let path_env = std::env::var("PATH").unwrap_or_default();
    let mut results = Vec::new();

    for path_entry in path_env.split(':') {
        if !path_entry.is_empty() {
            let classification = classify_path(path_entry);
            let level = classification.level();

            results.push(PathAuditResult {
                path: path_entry.to_string(),
                classification,
                level,
            });
        }
    }

    results
}

pub fn print_audit_report(results: &[PathAuditResult], json: bool) -> Result<()> {
    if json {
        let json_output = serde_json::to_string_pretty(&results).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("JSON serialization failed: {}", e),
            )
        })?;
        println!("{}", json_output);
        return Ok(());
    }

    let mut error_count = 0;
    let mut warn_count = 0;
    let mut info_count = 0;

    println!("=== PATH Audit Report ===");
    if let Ok(path_env) = std::env::var("PATH") {
        println!("Current PATH: {}", path_env);
    }
    println!();

    for result in results {
        let (emoji, label) = match result.level {
            AuditLevel::Error => {
                error_count += 1;
                ("❌", "ERROR")
            }
            AuditLevel::Warn => {
                warn_count += 1;
                ("⚠️ ", "WARN ")
            }
            AuditLevel::Info => {
                info_count += 1;
                ("ℹ️ ", "INFO ")
            }
        };

        println!(
            "{} {} [{}]: {}",
            emoji,
            label,
            result.classification.description(),
            result.path
        );
    }

    println!();
    println!("=== Summary ===");
    println!("Errors: {}", error_count);
    println!("Warnings: {}", warn_count);
    println!("Info: {}", info_count);
    println!("Total entries: {}", results.len());

    Ok(())
}

pub fn audit_command(json: bool) -> Result<()> {
    let results = audit_path_env();
    print_audit_report(&results, json)?;

    // Return error code if there are any path classification errors
    let error_count = results
        .iter()
        .filter(|r| r.level == AuditLevel::Error)
        .count();
    if error_count > 0 {
        return Err(DxError::new(
            DxErrorCode::DXE1001,
            format!("Found {} path impurities in audit", error_count),
        ));
    }

    Ok(())
}

// Shell tracing functionality
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellTraceReport {
    pub shell: String,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn clean_file_path(raw: &str) -> String {
    let mut s = raw.trim().trim_matches('"').trim_matches('\'').to_string();
    if let Ok(home) = std::env::var("HOME") {
        if s.starts_with("~") {
            s = s.replacen("~", &home, 1);
        } else if s.starts_with("$HOME/") {
            s = s.replacen("$HOME", &home, 1);
        }
    }
    // Drop trailing shell redirections or inline comments if present
    if let Some((first, _)) = s.split_once(' ') {
        // Heuristic: keep first token unless it's obviously incomplete
        // (We will not split if quotes were present; already stripped above.)
        if Path::new(first).is_absolute() || first.starts_with('/') || first.starts_with('.') {
            s = first.to_string();
        }
    }
    s
}

fn dedup_preserve_order(xs: Vec<String>) -> Vec<String> {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for x in xs {
        if seen.insert(x.clone()) {
            out.push(x);
        }
    }
    out
}

fn trace_zsh() -> Result<Vec<String>> {
    let output = Command::new("zsh")
        .args(["-o", "SOURCE_TRACE", "-i", "-c", "exit"])
        .output()
        .map_err(|e| DxError::new(DxErrorCode::DXE1001, format!("Failed to run zsh: {}", e)))?;

    let mut text = String::new();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    text.push_str(&String::from_utf8_lossy(&output.stderr));

    // Match common zsh SOURCE_TRACE formats
    let re1 = Regex::new(r"^source:\s+(.+)$").unwrap();
    let re2 = Regex::new(r"^source:\s+file\s+(.+)$").unwrap();
    let re3 = Regex::new(r"^\s*sourcing\s+(.+)$").unwrap();

    let mut files = Vec::new();
    for line in text.lines() {
        if let Some(c) = re1
            .captures(line)
            .or_else(|| re2.captures(line))
            .or_else(|| re3.captures(line))
        {
            let file = clean_file_path(c.get(1).unwrap().as_str());
            files.push(file);
        }
    }
    Ok(dedup_preserve_order(files))
}

fn trace_bash() -> Result<Vec<String>> {
    let output = Command::new("bash")
        .args(["-x", "-i", "-c", "exit"])
        .output()
        .map_err(|e| DxError::new(DxErrorCode::DXE1001, format!("Failed to run bash: {}", e)))?;

    let mut text = String::new();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    text.push_str(&String::from_utf8_lossy(&output.stderr));

    // + . /path or + source /path
    let re = Regex::new(r"^\+\s*(?:\.|source)\s+(.+)$").unwrap();
    let mut files = Vec::new();
    for line in text.lines() {
        if let Some(c) = re.captures(line) {
            let file = clean_file_path(c.get(1).unwrap().as_str());
            files.push(file);
        }
    }
    Ok(dedup_preserve_order(files))
}

fn trace_fish() -> Result<Vec<String>> {
    let output = Command::new("fish")
        .args(["--debug=1", "--private", "-c", "exit"])
        .output()
        .map_err(|e| DxError::new(DxErrorCode::DXE1001, format!("Failed to run fish: {}", e)))?;

    let mut text = String::new();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    text.push_str(&String::from_utf8_lossy(&output.stderr));

    let re = Regex::new(r"^sourcing file\s+(.+)$").unwrap();
    let mut files = Vec::new();
    for line in text.lines() {
        if let Some(c) = re.captures(line) {
            let file = clean_file_path(c.get(1).unwrap().as_str());
            files.push(file);
        }
    }
    Ok(dedup_preserve_order(files))
}

fn print_env_trace_report(reports: &[ShellTraceReport], json: bool) -> Result<()> {
    if json {
        let json_output = serde_json::to_string_pretty(&reports).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("JSON serialization failed: {}", e),
            )
        })?;
        println!("{}", json_output);
        return Ok(());
    }

    println!("=== Shell Startup Trace ===");
    for rep in reports {
        println!();
        println!("{}:", rep.shell);
        if let Some(err) = &rep.error {
            println!("  error: {}", err);
            continue;
        }
        if rep.files.is_empty() {
            println!("  (no sourced files detected)");
            continue;
        }
        for (i, f) in rep.files.iter().enumerate() {
            println!("  {:>2}. {}", i + 1, f);
        }
    }
    Ok(())
}

pub fn audit_env_trace(shells_arg: Option<&str>, json: bool) -> Result<()> {
    // Decide which shells to run
    let shells: Vec<&str> = if let Some(s) = shells_arg {
        s.split(',')
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .collect()
    } else {
        vec!["zsh", "bash", "fish"]
    };

    let mut reports: Vec<ShellTraceReport> = Vec::new();

    for sh in shells {
        // Validate availability
        if which::which(sh).is_err() {
            reports.push(ShellTraceReport {
                shell: sh.to_string(),
                files: vec![],
                error: Some(format!("{} not found on PATH", sh)),
            });
            continue;
        }

        let res = match sh {
            "zsh" => trace_zsh(),
            "bash" => trace_bash(),
            "fish" => trace_fish(),
            other => Err(DxError::new(
                DxErrorCode::DXE1010,
                format!("Unsupported shell: {}", other),
            )),
        };

        match res {
            Ok(files) => reports.push(ShellTraceReport {
                shell: sh.to_string(),
                files,
                error: None,
            }),
            Err(e) => reports.push(ShellTraceReport {
                shell: sh.to_string(),
                files: vec![],
                error: Some(e.to_string()),
            }),
        }
    }

    print_env_trace_report(&reports, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nix_store_classification() {
        assert_eq!(
            classify_path("/nix/store/abc123-hello/bin"),
            PathClassification::NixStore
        );
    }

    #[test]
    fn test_host_path_classification() {
        assert_eq!(
            classify_path("/usr/local/bin"),
            PathClassification::HostPath
        );
        assert_eq!(
            classify_path("/opt/homebrew/bin"),
            PathClassification::HostPath
        );
    }

    #[test]
    fn test_nix_profile_classification() {
        assert_eq!(
            classify_path("/nix/var/nix/profiles/default/bin"),
            PathClassification::NixProfile
        );
    }

    #[test]
    fn test_audit_levels() {
        assert_eq!(PathClassification::NixStore.level(), AuditLevel::Info);
        assert_eq!(PathClassification::HostPath.level(), AuditLevel::Error);
        assert_eq!(PathClassification::NixProfile.level(), AuditLevel::Warn);
    }

    #[test]
    fn test_bash_parser() {
        let re = Regex::new(r"^\+\s*(?:\.|source)\s+(.+)$").unwrap();
        let line1 = "+ . /etc/bashrc";
        let line2 = "+ source \"$HOME/.bashrc\"";
        assert_eq!(
            re.captures(line1).unwrap().get(1).unwrap().as_str(),
            "/etc/bashrc"
        );
        assert_eq!(
            clean_file_path(re.captures(line2).unwrap().get(1).unwrap().as_str())
                .ends_with("/.bashrc"),
            true
        );
    }

    #[test]
    fn test_fish_parser() {
        let re = Regex::new(r"^sourcing file\s+(.+)$").unwrap();
        let line = "sourcing file /etc/fish/config.fish";
        assert_eq!(
            re.captures(line).unwrap().get(1).unwrap().as_str(),
            "/etc/fish/config.fish"
        );
    }

    #[test]
    fn test_zsh_parser() {
        let re1 = Regex::new(r"^source:\s+(.+)$").unwrap();
        let re2 = Regex::new(r"^source:\s+file\s+(.+)$").unwrap();
        assert_eq!(
            re1.captures("source: /etc/zshenv")
                .unwrap()
                .get(1)
                .unwrap()
                .as_str(),
            "/etc/zshenv"
        );
        assert_eq!(
            re2.captures("source: file /Users/me/.zshrc")
                .unwrap()
                .get(1)
                .unwrap()
                .as_str(),
            "/Users/me/.zshrc"
        );
    }

    #[test]
    fn test_clean_file_path() {
        assert_eq!(clean_file_path("\"/etc/bashrc\""), "/etc/bashrc");
        assert_eq!(clean_file_path("'/home/user/.zshrc'"), "/home/user/.zshrc");
        // Test HOME expansion
        std::env::set_var("HOME", "/home/test");
        assert_eq!(clean_file_path("$HOME/.zshrc"), "/home/test/.zshrc");
        assert_eq!(clean_file_path("~/.bashrc"), "/home/test/.bashrc");
    }
}
