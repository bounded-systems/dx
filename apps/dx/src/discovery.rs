use crate::errors::{DxError, Result};
use crate::help;
use crate::xdg_paths::{DxPaths, ExtensionDir};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// Target for command execution
#[derive(Debug)]
pub enum Target {
    /// Direct execution of a specific binary
    Direct { path: PathBuf },
    /// Router script that receives the command as first argument
    Router { path: PathBuf, first_arg: String },
}

impl Target {
    pub fn path(&self) -> &Path {
        match self {
            Self::Direct { path } => path,
            Self::Router { path, .. } => path,
        }
    }
}

/// Check if a path points to an executable file
pub fn is_executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }

    // Unix permission check
    #[cfg(unix)]
    {
        if let Ok(metadata) = path.metadata() {
            let mode = metadata.permissions().mode();
            return mode & 0o111 != 0;
        }
    }

    // Fallback for non-Unix platforms
    #[cfg(not(unix))]
    {
        return true;
    }

    false
}

/// Generate PATH fallback command name
pub fn path_fallback_name(ext: &str, cmd: &str) -> String {
    format!("dx-ext-{}-{}", ext, cmd)
}

/// Discover extension command using the exact priority order
pub fn discover(ext: &str, cmd: &str) -> Result<Target> {
    let dx_paths = DxPaths::new().map_err(|_| DxError::extension_not_found(ext))?;

    // Priority 1: ~/.config/dx/ext/<ext>/bin/<cmd>
    let config_ext_dir = ExtensionDir::new(dx_paths.config_ext_dir(ext));
    let config_direct = config_ext_dir.bin_command(cmd);
    if is_executable(&config_direct) {
        return Ok(Target::Direct {
            path: config_direct,
        });
    }

    // Priority 2: ~/.config/dx/ext/<ext>/dx-ext (router)
    let config_router = config_ext_dir.router_path();
    if is_executable(&config_router) {
        return Ok(Target::Router {
            path: config_router,
            first_arg: cmd.to_string(),
        });
    }

    // Priority 3: ./.dx/ext/<ext>/bin/<cmd>
    let repo_ext_dir = ExtensionDir::new(dx_paths.repo_local_ext_dir(ext));
    let repo_direct = repo_ext_dir.bin_command(cmd);
    if is_executable(&repo_direct) {
        return Ok(Target::Direct { path: repo_direct });
    }

    // Priority 4: ./.dx/ext/<ext>/dx-ext (router)
    let repo_router = repo_ext_dir.router_path();
    if is_executable(&repo_router) {
        return Ok(Target::Router {
            path: repo_router,
            first_arg: cmd.to_string(),
        });
    }

    // Priority 5: PATH fallback: dx-ext-<ext>-<cmd>
    let fallback_name = path_fallback_name(ext, cmd);
    if let Ok(path) = which::which(&fallback_name) {
        return Ok(Target::Direct { path });
    }

    // Check if extension exists but command doesn't
    if config_ext_dir.exists() || repo_ext_dir.exists() {
        Err(DxError::command_not_found(ext, cmd))
    } else {
        Err(DxError::extension_not_found(ext))
    }
}

/// Check if a specific file exists but is not executable (for better error messages)
pub fn check_permission_error(ext: &str, cmd: &str) -> Option<DxError> {
    let dx_paths = match DxPaths::new() {
        Ok(paths) => paths,
        Err(_) => return None,
    };

    let candidates = [
        ExtensionDir::new(dx_paths.config_ext_dir(ext)).bin_command(cmd),
        ExtensionDir::new(dx_paths.config_ext_dir(ext)).router_path(),
        ExtensionDir::new(dx_paths.repo_local_ext_dir(ext)).bin_command(cmd),
        ExtensionDir::new(dx_paths.repo_local_ext_dir(ext)).router_path(),
    ];

    for candidate in &candidates {
        if candidate.exists() && !is_executable(candidate) {
            return Some(DxError::permission_denied(candidate));
        }
    }

    None
}

/// Resolve legacy alias to canonical extension spec
pub fn resolve_alias_to_spec(legacy: &str) -> Option<String> {
    let tree = help::collect_help();

    if let Some(target) = tree.aliases.get(legacy) {
        match &target.resource {
            Some(resource) => Some(format!("{}:{}:{}", target.domain, resource, target.verb)),
            None => Some(format!("{}:{}", target.domain, target.verb)),
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_fallback_name() {
        assert_eq!(path_fallback_name("core", "setup"), "dx-ext-core-setup");
        assert_eq!(
            path_fallback_name("services", "gitea:up"),
            "dx-ext-services-gitea:up"
        );
    }

    #[test]
    fn test_is_executable_nonexistent() {
        assert!(!is_executable(Path::new("/nonexistent/file")));
    }
}
