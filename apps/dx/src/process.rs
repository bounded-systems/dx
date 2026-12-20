use crate::errors::{DxError, Result};
use nix::unistd::getppid;

/// Get the command name of the parent process
/// Returns None if detection fails or output is invalid
pub fn parent_cmdline() -> Result<Option<String>> {
    // Get parent PID
    let ppid = getppid();
    
    // Use platform-specific ps command
    #[cfg(target_os = "macos")]
    let ps_cmd = vec!["ps", "-o", "comm=", "-p"];
    #[cfg(target_os = "linux")] 
    let ps_cmd = vec!["ps", "-o", "comm=", "-p"];
    
    // Execute ps command and parse output
    let output = std::process::Command::new(ps_cmd[0])
        .args(&ps_cmd[1..])
        .arg(ppid.to_string())
        .output()
        .map_err(|e| DxError::process_detection_failed(format!("Failed to execute ps: {}", e)))?;
        
    if output.status.success() {
        String::from_utf8(output.stdout)
            .map_err(|e| DxError::invalid_process_output(format!("Invalid UTF-8 in ps output: {}", e)))
            .map(|s| Some(s.trim().to_string()))
    } else {
        Ok(None)
    }
}

/// Check if current process was spawned by a nix-shell
/// Returns true if parent process matches known nix patterns
pub fn spawned_by_nix_shell() -> Result<bool> {
    let nix_patterns = vec!["nix-shell", "nix ", "nix\n"];
    
    if let Some(cmd) = parent_cmdline()? {
        Ok(nix_patterns.iter().any(|p| cmd.contains(p)))
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parent_cmdline() {
        let cmd = parent_cmdline().unwrap();
        assert!(cmd.is_some());
    }

    #[test]
    fn test_nix_shell_detection() {
        // Basic test - real detection requires integration test
        let is_nix = spawned_by_nix_shell().unwrap();
        assert!(!is_nix); // Should be false in test environment
    }
}
