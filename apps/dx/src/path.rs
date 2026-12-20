use crate::errors::{DxError, DxErrorCode, Result};
use std::env;

/// Print current PATH with numbered entries
pub fn print() -> Result<()> {
    let path = env::var("PATH").unwrap_or_default();

    if path.is_empty() {
        println!("PATH is empty");
        return Ok(());
    }

    for (i, segment) in path.split(':').enumerate() {
        println!("{:2} {}", i + 1, segment);
    }

    Ok(())
}

/// Check if PATH is deterministic and properly gated
pub fn doctor() -> Result<()> {
    let home = env::var("HOME").unwrap_or_default();
    let want = vec![
        format!("{}/.dx/bin", home),
        "/usr/bin".to_string(),
        "/bin".to_string(),
        "/sbin".to_string(),
    ];

    let got: Vec<String> = env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|s| s.to_string())
        .collect();

    let ok = got == want;
    let gated = env::var_os("DX_SHELL_GATED").is_some();

    if !ok {
        eprintln!("❌ dx: PATH not deterministic.");
        eprintln!("  want: {}", want.join(":"));
        eprintln!("  got : {}", got.join(":"));
        eprintln!();
        eprintln!("Fix:");
        eprintln!("  1. Ensure ~/.zshenv sets: export PATH=\"$HOME/.dx/bin:/usr/bin:/bin:/sbin\"");
        eprintln!("  2. Start a new shell session: exec zsh -l");
        return Err(DxError::new(DxErrorCode::DXE1001, "PATH not deterministic"));
    }

    // Check for common violations
    let violations = check_violations(&got);

    println!("✅ dx: PATH deterministic");
    println!("   Baseline: {}", got.join(":"));

    if gated {
        println!("✅ dx: Shell is gated (DX_SHELL_GATED=1)");
    } else {
        println!("⚠️  dx: Shell not marked as gated (missing DX_SHELL_GATED)");
    }

    if !violations.is_empty() {
        println!();
        println!("⚠️  Potential issues detected:");
        for violation in violations {
            println!("   • {}", violation);
        }
    }

    // Check shim directory
    let dx_bin = format!("{}/.dx/bin", home);
    if !std::path::Path::new(&dx_bin).exists() {
        println!("⚠️  dx: Shim directory missing: {}", dx_bin);
        println!("   Run: mkdir -p {}", dx_bin);
    } else {
        let count = count_shims(&dx_bin);
        println!("✅ dx: Shim directory exists with {} entries", count);
    }

    Ok(())
}

/// Check for common PATH violations
fn check_violations(path_segments: &[String]) -> Vec<String> {
    let mut violations = Vec::new();

    // Check for polluting directories
    let polluting = [
        "/usr/local/bin",
        "/opt/homebrew/bin",
        "/opt/local/bin",
        // Note: /usr/bin is allowed in our strict baseline
    ];

    for segment in path_segments {
        if polluting.contains(&segment.as_str()) {
            violations.push(format!("Polluting directory in PATH: {}", segment));
        }
    }

    // Check for Nix paths (should only be in devshells)
    for segment in path_segments {
        if segment.starts_with("/nix/store/") {
            violations.push(format!("Nix store path in login PATH: {}", segment));
        }
        // Check for internal nix paths that should never be on PATH
        if segment.contains(".dx/internal/nix/bin") {
            violations.push(format!(
                "Internal nix path should not be on PATH: {}",
                segment
            ));
        }
    }

    violations
}

/// Count shims in dx bin directory
fn count_shims(dx_bin: &str) -> usize {
    std::fs::read_dir(dx_bin)
        .map(|entries| entries.count())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_violations() {
        let clean_path = vec![
            "/Users/test/.dx/bin".to_string(),
            "/usr/bin".to_string(),
            "/bin".to_string(),
            "/sbin".to_string(),
        ];
        assert!(check_violations(&clean_path).is_empty());

        let dirty_path = vec![
            "/Users/test/.dx/bin".to_string(),
            "/usr/local/bin".to_string(),                   // polluting
            "/Users/test/.dx/internal/nix/bin".to_string(), // internal nix should not be on PATH
            "/usr/bin".to_string(),
            "/bin".to_string(),
            "/sbin".to_string(),
        ];
        let violations = check_violations(&dirty_path);
        assert!(violations.len() >= 2);
        assert!(violations.iter().any(|v| v.contains("/usr/local/bin")));
        assert!(violations.iter().any(|v| v.contains("internal/nix/bin")));
    }
}
