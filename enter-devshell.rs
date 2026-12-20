#!/usr/bin/env -S cargo +stable --quiet
//! A Rust script to enter the devshell bypassing dx path guards
//!
//! Usage: 
//!   ./enter-devshell.rs [shell-name]
//!   ./enter-devshell.rs pure  # enter pure devshell  
//!   ./enter-devshell.rs       # enter default devshell

use std::env;
use std::process::Command;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let shell = env::args().nth(1).unwrap_or_else(|| "default".to_string());
    
    // Find nix executable
    let nix_paths = [
        "/nix/var/nix/profiles/default/bin/nix",
        "/usr/bin/nix", // fallback
        "/usr/local/bin/nix", // another fallback
    ];
    
    let nix_path = nix_paths
        .iter()
        .find(|path| std::fs::metadata(path).is_ok())
        .ok_or("Could not find nix executable")?;
    
    println!("🚀 Entering devshell: .#{}", shell);
    
    // Construct the shell attribute
    let shell_attr = if shell == "default" {
        ".#default".to_string()
    } else {
        format!(".#{}", shell)
    };
    
    // Execute nix develop
    let status = Command::new(nix_path)
        .args(["develop", &shell_attr])
        .status()?;
        
    if !status.success() {
        eprintln!("❌ Failed to enter devshell");
        std::process::exit(status.code().unwrap_or(1));
    }
    
    Ok(())
}
