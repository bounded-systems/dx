use crate::discovery::is_executable;
use crate::errors::{DxError, Result};
use crate::routing::CommandSpec;
use crate::xdg_paths::{DxPaths, ExtensionDir};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::process::Command;

/// Built-in help command
pub fn help_command(topic: Option<&str>) -> Result<()> {
    match topic {
        Some("ext") => print_ext_help(),
        Some(topic) => {
            eprintln!("Unknown help topic: {}", topic);
            crate::help::print_help();
            Ok(())
        }
        None => {
            crate::help::print_help();
            Ok(())
        }
    }
}

fn print_ext_help() -> Result<()> {
    println!("dx ext - Extension management\n");
    println!("Commands:");
    println!("  list             List installed extensions");
    println!("  which <spec>     Show filesystem path to command");
    println!("  install <ext>    Install extension (delegates to dx-install)\n");

    println!("Install options (passed to dx-install):");
    println!("  --refresh        Force refresh cache");
    println!("  --dry-run        Verify without installing");
    println!("  --sarif          Output SARIF JSON");
    println!("  --allow-re <re>  Override origin allow regex");

    Ok(())
}

/// Built-in version command
pub fn version_command() -> Result<()> {
    println!(
        "dx {} (deterministic, offline-first)",
        env!("CARGO_PKG_VERSION")
    );

    // Optionally show installer version if dx-install supports --version
    if let Ok(output) = Command::new("dx-install").arg("--version").output() {
        if output.status.success() {
            let version_str = String::from_utf8_lossy(&output.stdout);
            println!("dx-install: {}", version_str.trim());
        }
    }

    Ok(())
}

/// List installed extensions
pub fn ext_list_command() -> Result<()> {
    let dx_paths = DxPaths::new().map_err(|_| {
        DxError::new(
            crate::errors::DxErrorCode::DXE1001,
            "Failed to initialize XDG paths",
        )
    })?;

    println!("Installed extensions:\n");

    // Check XDG config extensions
    let config_ext_root = dx_paths.config_root.join("ext");
    if config_ext_root.exists() {
        println!("System extensions ({}):", config_ext_root.display());
        if let Ok(entries) = fs::read_dir(&config_ext_root) {
            for entry in entries.flatten() {
                if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                    let ext_name = entry.file_name();
                    let ext_name_str = ext_name.to_string_lossy();

                    // Check for commands
                    let ext_dir = ExtensionDir::new(entry.path());
                    let mut commands = Vec::new();

                    // Check bin/ directory
                    if let Ok(bin_entries) = fs::read_dir(ext_dir.bin_dir()) {
                        for bin_entry in bin_entries.flatten() {
                            if is_executable(&bin_entry.path()) {
                                commands.push(bin_entry.file_name().to_string_lossy().to_string());
                            }
                        }
                    }

                    // Check for router
                    if is_executable(&ext_dir.router_path()) {
                        commands.push("* (router)".to_string());
                    }

                    if commands.is_empty() {
                        println!("  {} (no commands)", ext_name_str);
                    } else {
                        println!("  {} ({})", ext_name_str, commands.join(", "));
                    }
                }
            }
        }
        println!();
    }

    // Check repo-local extensions
    let repo_ext_root = dx_paths.repo_local_ext_dir("");
    let repo_ext_parent = repo_ext_root.parent().unwrap().join("ext");
    if repo_ext_parent.exists() {
        println!("Repo-local extensions ({}):", repo_ext_parent.display());
        if let Ok(entries) = fs::read_dir(&repo_ext_parent) {
            for entry in entries.flatten() {
                if entry.file_type().map(|ft| ft.is_dir()).unwrap_or(false) {
                    let ext_name = entry.file_name();
                    println!("  {}", ext_name.to_string_lossy());
                }
            }
        }
    }

    Ok(())
}

/// Show which command resolves to which path
pub fn ext_which_command(spec: &str) -> Result<()> {
    let parsed = CommandSpec::parse(spec)?;

    match crate::discovery::discover(&parsed.extension, &parsed.command) {
        Ok(target) => {
            match target {
                crate::discovery::Target::Direct { path } => {
                    println!("{} -> {} (direct)", parsed.display(), path.display());
                }
                crate::discovery::Target::Router { path, first_arg } => {
                    println!(
                        "{} -> {} {} (router)",
                        parsed.display(),
                        path.display(),
                        first_arg
                    );
                }
            }
            Ok(())
        }
        Err(err) => {
            eprintln!("dx: [{}] {}", err.code, err.short);
            std::process::exit(1);
        }
    }
}

/// Install extension (delegate to dx-install)
pub fn ext_install_command(ext: &str, args: &[String]) -> Result<()> {
    let mut cmd = Command::new("dx-install");
    cmd.arg(ext);

    // Map arguments to environment variables for dx-install
    let mut env_vars = Vec::new();
    let mut skip_next = false;

    for (i, arg) in args.iter().enumerate() {
        if skip_next {
            skip_next = false;
            continue;
        }

        match arg.as_str() {
            "--refresh" => env_vars.push(("DX_REFRESH", "1")),
            "--dry-run" => env_vars.push(("DX_DRYRUN", "1")),
            "--sarif" => env_vars.push(("DX_SARIF", "1")),
            "--allow-re" => {
                if let Some(regex) = args.get(i + 1) {
                    env_vars.push(("DX_ALLOW_RE", regex.as_str()));
                    skip_next = true;
                } else {
                    return Err(DxError::new(
                        crate::errors::DxErrorCode::DXE1010,
                        "Missing value for --allow-re",
                    ));
                }
            }
            _ => {
                // Unknown argument, pass through
                cmd.arg(arg);
            }
        }
    }

    // Set environment variables
    for (key, value) in env_vars {
        cmd.env(key, value);
    }

    // Inherit stdio and execute
    let status = cmd
        .status()
        .map_err(|err| DxError::execution_failed(&err))?;

    std::process::exit(crate::exec::status_to_exit_code(status));
}
