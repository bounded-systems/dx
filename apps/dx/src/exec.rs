use crate::discovery::Target;
use crate::errors::{DxError, Result};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus};

/// Run a target with the given user arguments
pub fn run_target(target: Target, user_args: &[String]) -> Result<ExitStatus> {
    let mut cmd = Command::new(target.path());

    // For router targets, pass the command name as the first argument
    match &target {
        Target::Direct { .. } => {
            // Direct execution: just pass user args
            cmd.args(user_args);
        }
        Target::Router { first_arg, .. } => {
            // Router execution: pass command name then user args
            cmd.arg(first_arg);
            cmd.args(user_args);
        }
    }

    // Inherit stdio so extensions "own" the UX
    let status = cmd
        .status()
        .map_err(|err| DxError::execution_failed(&err))?;

    Ok(status)
}

/// Convert exit status to exit code, handling signals appropriately
pub fn status_to_exit_code(status: ExitStatus) -> i32 {
    // Check if process exited normally
    if let Some(code) = status.code() {
        return code;
    }

    // On Unix, check if terminated by signal
    #[cfg(unix)]
    {
        if let Some(signal) = status.signal() {
            // Convention: exit 128 + signal number
            return 128 + signal;
        }
    }

    // Fallback for unknown exit status
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn test_status_to_exit_code_success() {
        let status = std::process::Command::new("true")
            .status()
            .expect("failed to run true");
        assert_eq!(status_to_exit_code(status), 0);
    }

    #[test]
    fn test_status_to_exit_code_failure() {
        let status = std::process::Command::new("false")
            .status()
            .expect("failed to run false");
        assert_eq!(status_to_exit_code(status), 1);
    }
}
