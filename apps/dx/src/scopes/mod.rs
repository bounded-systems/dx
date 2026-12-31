pub mod container;
pub mod doctor;
pub mod flake;
/// Modular scope system for dx CLI
/// Each scope (host, shell, container, etc.) provides its own typed Check/Build/Run structs
pub mod host;
pub mod pod;
pub mod shell;
#[cfg(test)]
pub mod test_env;
pub mod tool;

// Re-export for easy access
pub use container as Container;
pub use doctor as Doctor;
pub use flake as Flake;
pub use host as Host;
pub use pod as Pod;
pub use shell as Shell;
pub use tool as Tool;

/// Say how the command in a container ended. If it failed, dx ends here with the same code,
/// so that a script sees the failure.
fn end_as_container(status: std::process::ExitStatus) {
    if status.success() {
        eprintln!("✅ Container completed successfully");
        return;
    }
    let code = status.code().unwrap_or(1);
    eprintln!("⚠️  Container exited with code: {code}");
    std::process::exit(code);
}
