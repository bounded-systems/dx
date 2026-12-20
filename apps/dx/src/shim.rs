use crate::errors::{DxError, DxErrorCode, Result};
use crate::xdg_paths::DxPaths;
use std::path::{Path, PathBuf};
use std::{fs, process::Command};

/// Read shim manifest from dx config
fn read_manifest(p: &Path) -> Result<Vec<String>> {
    if !p.exists() {
        return Ok(vec![]);
    }
    let raw = std::fs::read_to_string(p).map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to read manifest: {}", e),
        )
    })?;

    let mut out = vec![];
    for line in raw.lines() {
        let s = line.trim();
        if s.is_empty() || s.starts_with('#') {
            continue;
        }
        out.push(s.to_string());
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// Write shim manifest to dx config
fn write_manifest(p: &Path, tools: &[String]) -> Result<()> {
    let mut buf = String::from("# dx shims manifest — one tool per line\n");
    for t in tools {
        buf.push_str(t);
        buf.push('\n');
    }
    atomic_write(p, buf.as_bytes())
}

/// Atomic file write helper
fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let dir = path
        .parent()
        .ok_or_else(|| DxError::new(DxErrorCode::DXE1001, "No parent directory"))?;
    std::fs::create_dir_all(dir).map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to create directory: {}", e),
        )
    })?;

    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to create temp file: {}", e),
        )
    })?;
    tmp.write_all(bytes).map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to write temp file: {}", e),
        )
    })?;
    tmp.flush().map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to flush temp file: {}", e),
        )
    })?;
    tmp.as_file().sync_all().map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to sync temp file: {}", e),
        )
    })?;
    tmp.persist(path).map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to persist temp file: {}", e),
        )
    })?;
    Ok(())
}

/// Generate shim script content
fn shim_script(tool: &str) -> String {
    format!(
        r#"#!/bin/sh
# Managed by dx (do not edit). Tool: {tool}
if [ -n "${{DX_SHIM_TOOL:-}}" ]; then
  echo "dx: recursion detected in shim for {tool}" >&2
  exit 127
fi
if [ ! -x "${{HOME}}/.config/dx/bin/dx" ]; then
  echo "dx: missing ~/.config/dx/bin/dx — run dx env init" >&2
  exit 127
fi
export DX_SHIM_TOOL="{tool}"
exec "${{HOME}}/.config/dx/bin/dx" run "{tool}" "$@"
"#
    )
}

/// Install a single shim file
fn install_shim(bin_dir: &Path, tool: &str) -> Result<()> {
    std::fs::create_dir_all(bin_dir).map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to create bin directory: {}", e),
        )
    })?;

    let path = bin_dir.join(tool);
    let text = shim_script(tool);
    atomic_write(&path, text.as_bytes())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("Failed to set permissions: {}", e),
            )
        })?;
    }
    Ok(())
}

/// dx shim sync - create/refresh shims from manifest
pub fn shim_sync_command() -> Result<()> {
    let dx_paths = DxPaths::new()?;
    let manifest_path = dx_paths.config_home().join("shims.manifest");
    let bin_dir = dx_paths.config_home().join("bin");

    let mut tools = read_manifest(&manifest_path)?;
    if tools.is_empty() {
        tools = vec![
            "git".into(),
            "nix".into(),
            "cargo".into(),
            "rustc".into(),
            "just".into(),
            "jq".into(),
            "docker".into(),
            "docker-compose".into(),
        ];
        write_manifest(&manifest_path, &tools)?;
    }

    for t in &tools {
        install_shim(&bin_dir, t)?;
    }

    eprintln!("[dx] shims synced: {}", tools.join(", "));
    Ok(())
}

/// dx shim add <tools...> - add tools to manifest and sync
pub fn shim_add_command(new_tools: &[String]) -> Result<()> {
    let dx_paths = DxPaths::new()?;
    let manifest_path = dx_paths.config_home().join("shims.manifest");

    let mut tools = read_manifest(&manifest_path)?;
    tools.extend(
        new_tools
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
    );
    tools.sort();
    tools.dedup();
    write_manifest(&manifest_path, &tools)?;
    shim_sync_command()
}

/// dx shim rm <tools...> - remove tools from manifest and sync
pub fn shim_rm_command(del_tools: &[String]) -> Result<()> {
    let dx_paths = DxPaths::new()?;
    let manifest_path = dx_paths.config_home().join("shims.manifest");
    let bin_dir = dx_paths.config_home().join("bin");

    let mut tools = read_manifest(&manifest_path)?;
    let del: std::collections::HashSet<_> = del_tools.iter().collect();
    tools.retain(|t| !del.contains(&t));
    write_manifest(&manifest_path, &tools)?;

    // Remove files that no longer exist in manifest
    if bin_dir.exists() {
        for entry in std::fs::read_dir(&bin_dir).map_err(|e| {
            DxError::new(
                DxErrorCode::DXE1001,
                format!("Failed to read bin directory: {}", e),
            )
        })? {
            let entry = entry.map_err(|e| {
                DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Failed to read directory entry: {}", e),
                )
            })?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "dx" {
                continue;
            }
            if !tools.iter().any(|t| t == &name) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    shim_sync_command()
}

/// dx shim list - show manifest tools and installed shims
pub fn shim_list_command() -> Result<()> {
    let dx_paths = DxPaths::new()?;
    let manifest_path = dx_paths.config_home().join("shims.manifest");
    let bin_dir = dx_paths.config_home().join("bin");

    let tools = read_manifest(&manifest_path)?;
    println!("Manifest tools ({}):", tools.len());
    for t in tools {
        println!("  {}", t);
    }

    if bin_dir.exists() {
        println!("\nInstalled shims:");
        let mut names: Vec<_> = std::fs::read_dir(&bin_dir)
            .map_err(|e| {
                DxError::new(
                    DxErrorCode::DXE1001,
                    format!("Failed to read bin directory: {}", e),
                )
            })?
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().ok().map(|ft| ft.is_file()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        for n in names {
            println!("  {}", n);
        }
    }
    Ok(())
}

/// Resolve store-only PATH from devshell environment
fn resolve_devshell_path() -> Result<Vec<PathBuf>> {
    let mut parts: Vec<PathBuf> = Vec::new();
    let in_dev = std::env::var("IN_NIX_SHELL").is_ok()
        || std::env::var("NIX_DEVSHELL").is_ok()
        || std::env::var("DEVSHELL").is_ok()
        || std::env::var("DX_IN_DEV").is_ok();

    if in_dev {
        if let Ok(path) = std::env::var("PATH") {
            for p in path.split(':') {
                if p.starts_with("/nix/store/") {
                    parts.push(PathBuf::from(p));
                }
            }
        }
    } else {
        // Attempt nix print-dev-env; if nix is gated, advise allowing it
        let output = Command::new("nix").args(["print-dev-env"]).output();
        if let Ok(out) = output {
            let stdout = String::from_utf8_lossy(&out.stdout);
            for line in stdout.lines() {
                if let Some(eq) = line.find("PATH=") {
                    let val = line[eq + 5..].trim().trim_matches('\'').trim_matches('"');
                    for p in val.split(':') {
                        if p.starts_with("/nix/store/") {
                            parts.push(PathBuf::from(p));
                        }
                    }
                    break;
                }
            }
        } else {
            return Err(DxError::new(
                DxErrorCode::DXE1001,
                "nix not available; allow nix or enter devshell before using 'dx run'.",
            ));
        }
    }

    // Always keep dx bin first
    let dx_paths = DxPaths::new()?;
    let dx_bin = dx_paths.config_home().join("bin");
    parts.insert(0, dx_bin);

    Ok(parts)
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(p)
        .map(|m| m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

fn which_in(paths: &[PathBuf], tool: &str) -> Option<PathBuf> {
    for dir in paths {
        let cand = dir.join(tool);
        if cand.is_file() && (cfg!(windows) || is_executable(&cand)) {
            return Some(cand);
        }
    }
    None
}

/// dx run <tool> [args...] - run tool via fast router-backed execution
pub fn run_command(tool: &str, args: &[String]) -> Result<()> {
    // Set recursion guard
    if std::env::var("DX_SHIM_TOOL").is_err() {
        std::env::set_var("DX_SHIM_TOOL", tool);
    }

    // Check for router disable flag
    if std::env::var("DX_DISABLE_ROUTER").is_ok() {
        eprintln!("dx: router disabled, falling back to devshell PATH resolution");
        return run_command_legacy_fallback(tool, args);
    }

    // Try fast router path first
    match try_router_execution(tool, args) {
        Ok(()) => Ok(()),
        Err(e) => {
            // If router fails and legacy fallback is enabled, try it
            if std::env::var("DX_RUN_DEVPATH_FALLBACK").is_ok() {
                eprintln!("dx: router failed ({}), trying legacy fallback", e);
                run_command_legacy_fallback(tool, args)
            } else {
                Err(e)
            }
        }
    }
}

/// Fast router-backed execution (new path)
fn try_router_execution(tool: &str, args: &[String]) -> Result<()> {
    use routing::host_index::HostIndexResolver;

    // Load host index resolver
    let resolver = HostIndexResolver::new().map_err(|e| {
        DxError::new(
            DxErrorCode::DXE1001,
            format!("Failed to load host resolver: {}", e),
        )
    })?;

    let platform = {
        let triple = target_lexicon::HOST;
        format!("{}-{}", triple.architecture, triple.operating_system)
    };
    match resolver.resolve(tool, &platform) {
        Ok(Some(route)) => {
            // For now, execute all routes via host path directly
            // TODO: Add CommandRouter integration for NixPreferred category
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                let err = std::process::Command::new(&route.abs_path)
                    .args(args)
                    .exec(); // Replace current process
                Err(DxError::new(
                    DxErrorCode::DXE1001,
                    format!("exec failed: {}", err),
                ))
            }

            #[cfg(not(unix))]
            {
                let status = std::process::Command::new(&route.abs_path)
                    .args(args)
                    .status()
                    .map_err(|e| {
                        DxError::new(DxErrorCode::DXE1001, format!("Failed to execute: {}", e))
                    })?;
                std::process::exit(status.code().unwrap_or(1));
            }
        }
        Ok(None) => Err(DxError::new(
            DxErrorCode::DXE1001,
            format!(
                "Tool '{}' not found in routing index. Run 'dx router index refresh'",
                tool
            ),
        )),
        Err(e) => Err(DxError::new(
            DxErrorCode::DXE1001,
            format!("Router resolution failed: {}", e),
        )),
    }
}

/// Legacy fallback using nix print-dev-env (old path, for emergency use)
fn run_command_legacy_fallback(tool: &str, args: &[String]) -> Result<()> {
    let path_parts = resolve_devshell_path()?;
    if let Some(bin) = which_in(&path_parts, tool) {
        let mut env: Vec<(String, String)> = std::env::vars().collect();
        let new_path = path_parts
            .iter()
            .map(|p| p.to_string_lossy())
            .collect::<Vec<_>>()
            .join(":");
        env.retain(|(k, _)| k != "PATH");
        env.push(("PATH".into(), new_path));

        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let err = Command::new(&bin).args(args).env_clear().envs(env).exec();
            Err(DxError::new(
                DxErrorCode::DXE1001,
                format!("exec failed: {:?}", err),
            ))
        }

        #[cfg(not(unix))]
        {
            let status = Command::new(&bin)
                .args(args)
                .env_clear()
                .envs(env)
                .status()
                .map_err(|e| {
                    DxError::new(
                        DxErrorCode::DXE1001,
                        format!("Failed to run command: {}", e),
                    )
                })?;
            std::process::exit(status.code().unwrap_or(1));
        }
    } else {
        Err(DxError::new(
            DxErrorCode::DXE1001,
            format!(
                "tool '{}' not found in dev env PATH. Add it to devShell or home.packages.",
                tool
            ),
        ))
    }
}
