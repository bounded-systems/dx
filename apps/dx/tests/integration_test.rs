use anyhow::Result;
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use tempfile::TempDir;

// Helper to run dx command and collect output
fn run_dx(args: &[&str]) -> Result<(bool, String, String)> {
    let output = Command::new("cargo")
        .args(["run", "--"])
        .args(args)
        .output()?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    Ok((output.status.success(), stdout, stderr))
}

#[test]
fn test_pod_auto_switching() -> Result<()> {
    // Test pod auto-switch behavior in various states
    env::remove_var("DX_POD_ACTIVE");
    env::remove_var("DX_ALLOW_NESTED");
    env::remove_var("DX_DISABLE_AUTOSWITCH");

    // Outside pod -> should enter
    let (success, _, stderr) = run_dx(&["doctor", "pod-routing"])?;
    assert!(success);
    assert!(stderr.contains("enter(pod="));

    // Inside pod -> should switch
    env::set_var("DX_POD_ACTIVE", "1");
    let (success, _, stderr) = run_dx(&["doctor", "pod-routing"])?;
    assert!(success);
    assert!(stderr.contains("switch(pod="));

    // Inside pod + DX_DISABLE_AUTOSWITCH -> should warn
    env::set_var("DX_DISABLE_AUTOSWITCH", "1");
    let (success, _, stderr) = run_dx(&["doctor", "pod-routing"])?;
    assert!(success);
    assert!(stderr.contains("run-in-place(autoswitch=disabled)"));

    // Inside pod + DX_ALLOW_NESTED -> should nest
    env::remove_var("DX_DISABLE_AUTOSWITCH");
    env::set_var("DX_ALLOW_NESTED", "1");
    let (success, _, stderr) = run_dx(&["doctor", "pod-routing"])?;
    assert!(success);
    assert!(stderr.contains("run-in-place(nested=allowed)"));

    Ok(())
}

#[test]
fn test_routing_preview() -> Result<()> {
    // Test routing preview output format and accuracy
    env::remove_var("DX_POD_ACTIVE");
    env::remove_var("DX_DEV_SHELL_ACTIVE");

    // Test shell routing - simple
    let (success, stdout, _) = run_dx(&["doctor", "shell-routing"])?;
    assert!(success);
    assert!(stdout.trim().contains("enter(shell="));
    assert!(!stdout.contains("\n")); // Single line

    // Test shell routing - verbose
    let (success, stdout, _) = run_dx(&["doctor", "shell-routing", "--verbose"])?;
    assert!(success);
    assert!(stdout.contains("devshell="));
    assert!(stdout.contains("interactive="));

    // Test pod routing - simple
    let (success, stdout, _) = run_dx(&["doctor", "pod-routing"])?;
    assert!(success);
    assert!(stdout.trim().contains("enter(pod="));
    assert!(!stdout.contains("\n")); // Single line

    // Test pod routing - verbose
    let (success, stdout, _) = run_dx(&["doctor", "pod-routing", "--verbose"])?;
    assert!(success);
    assert!(stdout.contains("pod="));
    assert!(stdout.contains("interactive="));

    Ok(())
}

#[test]
fn test_self_build() -> Result<()> {
    let temp_dir = TempDir::new()?;
    let target_dir = temp_dir.path().join("target/debug");
    fs::create_dir_all(&target_dir)?;

    // Create test binary
    let binary_path = target_dir.join("dx");
    fs::write(&binary_path, b"#!/bin/sh\necho test")?;
    fs::set_permissions(&binary_path, fs::Permissions::from_mode(0o755))?;

    // Run self build
    let (success, _, stderr) = run_dx(&["self", "build", "--verbose"])?;
    assert!(success);
    assert!(stderr.contains("dx binary built"));

    // Verify symlink
    let dx_bin_dir = dirs::home_dir().unwrap().join(".dx/bin");
    assert!(dx_bin_dir.join("dx").exists());

    Ok(())
}
