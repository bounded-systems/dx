use crate::output::{Diagnostic, DiagnosticSummary, Level};
use anyhow::{Context, Result};
use regex::Regex;
use std::process::{Command, ExitStatus, Stdio};

/// Policy for denying warnings and info messages
#[derive(Debug, Clone)]
pub struct DenyPolicy {
    pub deny_warn: bool,
    pub deny_info: bool,
    pub active: bool, // false if --no-deny
}

impl DenyPolicy {
    pub fn from_flags(allow_warn: bool, allow_info: bool, no_deny: bool) -> Self {
        // Also check environment variables
        let env_allow_warn = std::env::var("DX_ALLOW_WARN").unwrap_or_default() == "1";
        let env_allow_info = std::env::var("DX_ALLOW_INFO").unwrap_or_default() == "1";
        let env_no_deny = std::env::var("DX_NO_DENY").unwrap_or_default() == "1";

        // New DX_WARNING_POLICY support - single env var to control policy
        let env_policy = std::env::var("DX_WARNING_POLICY").unwrap_or_else(|_| "error".to_string());
        let (policy_allow_warn, policy_no_deny) = match env_policy.as_str() {
            "off" | "disabled" | "none" => (true, true),   // allow warnings, disable gate
            "warn" => (true, false),                       // allow warnings, keep gate active
            _ /* "error" or unknown */ => (false, false),  // deny warnings (default strict)
        };

        let final_no_deny = no_deny || env_no_deny || policy_no_deny;
        let final_allow_warn = allow_warn || env_allow_warn || policy_allow_warn;
        let final_allow_info = allow_info || env_allow_info;

        Self {
            deny_warn: !final_allow_warn && !final_no_deny,
            deny_info: !final_allow_info && !final_no_deny,
            active: !final_no_deny,
        }
    }

    /// Default strict policy (warnings and info fail builds)
    pub fn strict() -> Self {
        Self {
            deny_warn: true,
            deny_info: true,
            active: true,
        }
    }

    /// Permissive policy (only errors fail builds)
    pub fn permissive() -> Self {
        Self {
            deny_warn: false,
            deny_info: false,
            active: false,
        }
    }
}

/// Result of running a command with captured output
#[derive(Debug)]
pub struct RunOutcome {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
    pub diagnostics: Vec<Diagnostic>,
}

impl RunOutcome {
    pub fn summary(&self) -> DiagnosticSummary {
        let mut summary = DiagnosticSummary::new();
        for diag in &self.diagnostics {
            summary.add_diagnostic(diag);
        }
        summary
    }
}

/// Run command with output capture and diagnostic parsing
pub fn run_with_capture(cmd: &mut Command) -> Result<RunOutcome> {
    // Ensure clean, parseable output
    cmd.env("NO_COLOR", "1")
        .env("CLICOLOR", "0")
        .env("TERM", "dumb")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let output = cmd
        .output()
        .with_context(|| format!("Failed to execute command: {:?}", cmd))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    let diagnostics = parse_diagnostics(&stderr);

    Ok(RunOutcome {
        status: output.status,
        stdout,
        stderr,
        diagnostics,
    })
}

/// Parse diagnostics from stderr output
pub fn parse_diagnostics(stderr: &str) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    // Rust compiler diagnostics
    let rust_patterns = [
        (r"^error(?:\[([^\]]+)\])?: (.+)$", Level::Error),
        (r"^warning(?:\[([^\]]+)\])?: (.+)$", Level::Warn),
        (r"^note: (.+)$", Level::Info),
    ];

    // Clippy diagnostics
    let clippy_patterns = [
        (r"^error: (.+)$", Level::Error),
        (r"^warning: (.+)$", Level::Warn),
        (r"^\s+= note: (.+)$", Level::Info),
    ];

    // Nix diagnostics (augmented with specific warning patterns)
    let nix_patterns = [
        (r"^error: (.+)$", Level::Error),
        (r"^warning: (.+)$", Level::Warn),
        (r"^warning: unknown setting.*$", Level::Warn),
        (r"^trace: warning: (.+)$", Level::Warn),
        (r"^trace: (.+)$", Level::Info),
    ];

    // Compile all patterns
    let mut all_patterns = Vec::new();
    for (pattern, level) in rust_patterns
        .iter()
        .chain(clippy_patterns.iter())
        .chain(nix_patterns.iter())
    {
        if let Ok(regex) = Regex::new(pattern) {
            all_patterns.push((regex, *level));
        }
    }

    // Parse each line
    for (line_num, line) in stderr.lines().enumerate() {
        for (regex, level) in &all_patterns {
            if let Some(captures) = regex.captures(line) {
                let code = captures.get(1).map(|m| m.as_str().to_string());
                let message = captures
                    .get(2)
                    .or_else(|| captures.get(1))
                    .map(|m| m.as_str().to_string())
                    .unwrap_or_else(|| line.to_string());

                diagnostics.push(Diagnostic {
                    severity: *level,
                    code,
                    message,
                    file: None, // TODO: Parse file names from output
                    line: Some((line_num + 1) as u32),
                });
                break; // Only match first pattern per line
            }
        }
    }

    // Sort diagnostics for deterministic output
    diagnostics.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.severity.cmp(&b.severity))
    });

    diagnostics
}

/// Enforce deny policy against diagnostics
pub fn enforce(policy: &DenyPolicy, diagnostics: &[Diagnostic]) -> Result<(), String> {
    if !policy.active {
        return Ok(());
    }

    let has_warnings = diagnostics
        .iter()
        .any(|d| matches!(d.severity, Level::Warn));
    let has_info = diagnostics
        .iter()
        .any(|d| matches!(d.severity, Level::Info));

    if (policy.deny_warn && has_warnings) || (policy.deny_info && has_info) {
        let mut msg = Vec::new();
        if policy.deny_warn && has_warnings {
            msg.push("warnings present");
        }
        if policy.deny_info && has_info {
            msg.push("info messages present");
        }
        return Err(msg.join("; "));
    }

    Ok(())
}

/// Build RUSTFLAGS for warning enforcement
pub fn rust_flags(policy: &DenyPolicy) -> String {
    if policy.active && policy.deny_warn {
        "-D warnings".to_string()
    } else {
        String::new()
    }
}

/// Build CLIPPY_ARGS for warning enforcement  
pub fn clippy_args(policy: &DenyPolicy) -> Vec<String> {
    if policy.active && policy.deny_warn {
        vec!["--".to_string(), "-D".to_string(), "warnings".to_string()]
    } else {
        vec![]
    }
}

/// Build RUSTDOCFLAGS for warning enforcement
pub fn rustdoc_flags(policy: &DenyPolicy) -> String {
    if policy.active && policy.deny_warn {
        "-D warnings".to_string()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_rust_warnings() {
        let stderr = r#"warning[E0dead_code]: function `foo` is never used
  --> src/main.rs:10:4
   |
10 | fn foo() {}
   |    ^^^
   |
   = note: `#[warn(dead_code)]` on by default

error[E0425]: cannot find value `bar` in this scope
  --> src/main.rs:15:5
   |
15 |     bar
   |     ^^^ not found in this scope
"#;

        let diags = parse_diagnostics(stderr);
        assert_eq!(diags.len(), 3);

        assert_eq!(diags[0].severity, Level::Warn);
        assert_eq!(diags[0].code, Some("E0dead_code".to_string()));
        assert!(diags[0].message.contains("function `foo` is never used"));

        assert_eq!(diags[1].severity, Level::Info);
        assert!(diags[1]
            .message
            .contains("`#[warn(dead_code)]` on by default"));

        assert_eq!(diags[2].severity, Level::Error);
        assert_eq!(diags[2].code, Some("E0425".to_string()));
        assert!(diags[2].message.contains("cannot find value `bar`"));
    }

    #[test]
    fn test_deny_policy_from_flags() {
        // Save original env to restore later
        let orig_policy = std::env::var("DX_WARNING_POLICY").ok();
        let orig_allow_warn = std::env::var("DX_ALLOW_WARN").ok();
        let orig_allow_info = std::env::var("DX_ALLOW_INFO").ok();
        let orig_no_deny = std::env::var("DX_NO_DENY").ok();

        // Clear environment for clean test
        std::env::remove_var("DX_WARNING_POLICY");
        std::env::remove_var("DX_ALLOW_WARN");
        std::env::remove_var("DX_ALLOW_INFO");
        std::env::remove_var("DX_NO_DENY");

        // Default strict (with new DX_WARNING_POLICY defaulting to "error")
        let policy = DenyPolicy::from_flags(false, false, false);
        assert!(policy.deny_warn);
        assert!(policy.deny_info);
        assert!(policy.active);

        // Allow warnings via flag
        let policy = DenyPolicy::from_flags(true, false, false);
        assert!(!policy.deny_warn);
        assert!(policy.deny_info);
        assert!(policy.active);

        // Disable all via flag
        let policy = DenyPolicy::from_flags(false, false, true);
        assert!(!policy.deny_warn);
        assert!(!policy.deny_info);
        assert!(!policy.active);

        // Restore original environment
        match orig_policy {
            Some(val) => std::env::set_var("DX_WARNING_POLICY", val),
            None => std::env::remove_var("DX_WARNING_POLICY"),
        }
        match orig_allow_warn {
            Some(val) => std::env::set_var("DX_ALLOW_WARN", val),
            None => std::env::remove_var("DX_ALLOW_WARN"),
        }
        match orig_allow_info {
            Some(val) => std::env::set_var("DX_ALLOW_INFO", val),
            None => std::env::remove_var("DX_ALLOW_INFO"),
        }
        match orig_no_deny {
            Some(val) => std::env::set_var("DX_NO_DENY", val),
            None => std::env::remove_var("DX_NO_DENY"),
        }
    }

    #[test]
    fn test_enforce() {
        let policy = DenyPolicy::strict();

        // No diagnostics - should pass
        let result = enforce(&policy, &[]);
        assert!(result.is_ok());

        // Warning - should fail
        let warning = Diagnostic {
            severity: Level::Warn,
            code: None,
            message: "test warning".to_string(),
            file: None,
            line: None,
        };
        let result = enforce(&policy, &[warning]);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("warnings present"));

        // Permissive policy - should pass
        let policy = DenyPolicy::permissive();
        let warning = Diagnostic {
            severity: Level::Warn,
            code: None,
            message: "test warning".to_string(),
            file: None,
            line: None,
        };
        let result = enforce(&policy, &[warning]);
        assert!(result.is_ok());
    }

    #[test]
    fn test_policy_env_modes() {
        // Save original value to restore later
        let orig_policy = std::env::var("DX_WARNING_POLICY").ok();

        // Test warn mode
        std::env::set_var("DX_WARNING_POLICY", "warn");
        let p = DenyPolicy::from_flags(false, false, false);
        assert!(!p.deny_warn);
        assert!(p.deny_info);
        assert!(p.active);

        // Test off mode
        std::env::set_var("DX_WARNING_POLICY", "off");
        let p = DenyPolicy::from_flags(false, false, false);
        assert!(!p.active);

        // Test error mode (default)
        std::env::set_var("DX_WARNING_POLICY", "error");
        let p = DenyPolicy::from_flags(false, false, false);
        assert!(p.deny_warn);
        assert!(p.deny_info);
        assert!(p.active);

        // Test default when not set
        std::env::remove_var("DX_WARNING_POLICY");
        let p = DenyPolicy::from_flags(false, false, false);
        assert!(p.deny_warn);
        assert!(p.deny_info);
        assert!(p.active);

        // Restore original value if it existed
        match orig_policy {
            Some(val) => std::env::set_var("DX_WARNING_POLICY", val),
            None => std::env::remove_var("DX_WARNING_POLICY"),
        }
    }

    #[test]
    fn test_rustdoc_flags() {
        let strict = DenyPolicy::strict();
        assert_eq!(rustdoc_flags(&strict), "-D warnings");

        let permissive = DenyPolicy::permissive();
        assert_eq!(rustdoc_flags(&permissive), "");
    }

    #[test]
    fn test_parse_nix_warning() {
        let stderr = r#"warning: unknown setting 'foo'
trace: warning: attr 'bar' is deprecated
trace: this is some trace
"#;
        let diags = parse_diagnostics(stderr);

        // Should have 3 diagnostics
        assert_eq!(diags.len(), 3);

        // Count by severity
        let warnings = diags
            .iter()
            .filter(|d| matches!(d.severity, Level::Warn))
            .count();
        let info = diags
            .iter()
            .filter(|d| matches!(d.severity, Level::Info))
            .count();

        assert_eq!(warnings, 2); // "warning: unknown setting" and "trace: warning:"
        assert_eq!(info, 1); // "trace: this is some trace"

        // Check specific messages
        assert!(diags.iter().any(|d| d.message.contains("unknown setting")));
        assert!(diags.iter().any(|d| d.message.contains("deprecated")));
        assert!(diags.iter().any(|d| d.message.contains("some trace")));
    }
}
