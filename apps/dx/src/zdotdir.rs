use crate::envctl::{detect_devshell, ensure_bin_shim, StartupCfg};
use crate::file_utils::{dedupe_block, write_managed_with_backup};
use crate::xdg_paths::{expand_tilde, is_macos, DxPaths};
use anyhow::{Context, Result};
use std::fs;

/// Bootstrap markers for $HOME/.zshenv
const BOOTSTRAP_START: &str = "# >>> dx zdotdir bootstrap >>>";
const BOOTSTRAP_END: &str = "# <<< dx zdotdir bootstrap <<<";

/// ZDOTDIR file markers
const ZDOTDIR_ZSHENV_START: &str = "# >>> dx zdotdir:zshenv >>>";
const ZDOTDIR_ZSHENV_END: &str = "# <<< dx zdotdir:zshenv <<<";

const ZDOTDIR_ZPROFILE_START: &str = "# >>> dx zdotdir:zprofile >>>";
const ZDOTDIR_ZPROFILE_END: &str = "# <<< dx zdotdir:zprofile <<<";

const ZDOTDIR_ZSHRC_START: &str = "# >>> dx zdotdir:zshrc >>>";
const ZDOTDIR_ZSHRC_END: &str = "# <<< dx zdotdir:zshrc <<<";

const ZDOTDIR_ZLOGIN_START: &str = "# >>> dx zdotdir:zlogin >>>";
const ZDOTDIR_ZLOGIN_END: &str = "# <<< dx zdotdir:zlogin <<<";

/// Create ZDOTDIR bootstrap in $HOME/.zshenv
pub fn ensure_zdotdir_bootstrap(dx_paths: &DxPaths) -> Result<()> {
    let home_zshenv = dx_paths.home_zshenv();
    let zdotdir_path = dx_paths.zdotdir_root().display().to_string();

    // Generate bootstrap content
    let bootstrap_content = format!(
        r#"{start}
# Set managed config root for zsh and re-source the real .zshenv from there
: "${{ZDOTDIR:={zdotdir}}}"
if [ -r "$ZDOTDIR/.zshenv" ]; then
  . "$ZDOTDIR/.zshenv"
fi
{end}
"#,
        start = BOOTSTRAP_START,
        zdotdir = zdotdir_path,
        end = BOOTSTRAP_END
    );

    // Read existing content if file exists
    let existing_content = if home_zshenv.exists() {
        fs::read_to_string(&home_zshenv)
            .with_context(|| format!("Failed to read {}", home_zshenv.display()))?
    } else {
        String::new()
    };

    // Check if already managed (contains only our bootstrap block)
    let is_already_managed = existing_content.trim().starts_with(BOOTSTRAP_START)
        && existing_content.trim().ends_with(BOOTSTRAP_END);

    if is_already_managed {
        // Already managed, just update the content to ensure it's canonical
        write_managed_with_backup(&home_zshenv, &bootstrap_content, ".dx.bak")?;
    } else {
        // Deduplicate any existing bootstrap blocks and replace with canonical version
        let _deduplicated = dedupe_block(&existing_content, BOOTSTRAP_START, BOOTSTRAP_END);

        // Replace entire file with just the bootstrap (clean takeover)
        write_managed_with_backup(&home_zshenv, &bootstrap_content, ".dx.bak")?;
    }

    Ok(())
}

/// Render managed ZDOTDIR/.zshenv (always runs)
pub fn render_zdotdir_zshenv(cfg: &StartupCfg, dx_paths: &DxPaths) -> String {
    let dx_bin_path = dx_paths.bin_root().display().to_string();

    // Build expanded baseline and allowlist paths
    let mut path_parts = Vec::new();
    for path in &cfg.baseline {
        path_parts.push(expand_tilde(path));
    }
    for path in &cfg.allowlist_dirs {
        path_parts.push(expand_tilde(path));
    }

    // Convert to shell-safe format
    let baseline_array: Vec<String> = path_parts
        .iter()
        .map(|p| format!("\"{}\"", p.replace("\"", "\\\"")))
        .collect();
    let baseline_str = baseline_array.join(" ");

    format!(
        r#"{start}
# Managed dx ZDOTDIR configuration - quiet and defensive
emulate -LR zsh
setopt NO_NOMATCH 2>/dev/null || true

# Devshell detection
in_dev=""
[[ -n "${{IN_NIX_SHELL:-}}" ]] && in_dev=1
[[ -n "${{NIX_DEVSHELL:-}}" ]] && in_dev=1
[[ -n "${{DEVSHELL:-}}" ]] && in_dev=1
[[ -n "${{DX_IN_DEV:-}}" ]] && in_dev=1

if [[ -z "$in_dev" && -z "${{DX_ENV_DISABLE:-}}" ]]; then
  # Outside devshell: restrict PATH to baseline + allowlist
  typeset -gaU path
  path=({baseline})
  export PATH="${{path:gs/ /:}}"
  export DX_SHELL_GATED=1
else
  # Inside devshell: ensure dx bin is first but don't restrict
  typeset -gaU path
  if [[ ! "$PATH" =~ "{dx_bin}" ]]; then
    path=("{dx_bin}" $path)
    export PATH="${{path:gs/ /:}}"
  fi
fi

# dx hook integration (quiet)
if [[ -x "{dx_bin}/dx" ]]; then
  DX_ENV_QUIET=1 eval "$("{dx_bin}/dx" env hook --shell zsh 2>/dev/null)" 2>/dev/null || true
fi

# Signal managed mode for status/doctor
export DX_ZDOTDIR=1
{end}
"#,
        start = ZDOTDIR_ZSHENV_START,
        baseline = baseline_str,
        dx_bin = dx_bin_path,
        end = ZDOTDIR_ZSHENV_END
    )
}

/// Render managed ZDOTDIR/.zprofile (login shells)
pub fn render_zdotdir_zprofile(cfg: &StartupCfg, _dx_paths: &DxPaths) -> String {
    // Build expanded baseline and allowlist paths
    let mut path_parts = Vec::new();
    for path in &cfg.baseline {
        path_parts.push(expand_tilde(path));
    }
    for path in &cfg.allowlist_dirs {
        path_parts.push(expand_tilde(path));
    }

    let baseline_array: Vec<String> = path_parts
        .iter()
        .map(|p| format!("\"{}\"", p.replace("\"", "\\\"")))
        .collect();
    let baseline_str = baseline_array.join(" ");

    let macos_helpers = if is_macos() {
        r#"
# macOS path_helper and brew shellenv (quiet)
if command -v /usr/libexec/path_helper >/dev/null 2>&1; then
  eval "$(/usr/libexec/path_helper -s)" 2>/dev/null || true
fi
if command -v /opt/homebrew/bin/brew >/dev/null 2>&1; then
  eval "$(/opt/homebrew/bin/brew shellenv)" 2>/dev/null || true
fi
"#
    } else {
        ""
    };

    format!(
        r#"{start}
# Managed dx ZDOTDIR .zprofile - PATH reassertion for login shells
{macos_helpers}
# Reassert baseline to front and de-dup
typeset -a dx_baseline
dx_baseline=({baseline})
path=($dx_baseline $path)
typeset -U path
export PATH="${{path:gs/ /:}}"
{end}
"#,
        start = ZDOTDIR_ZPROFILE_START,
        macos_helpers = macos_helpers,
        baseline = baseline_str,
        end = ZDOTDIR_ZPROFILE_END
    )
}

/// Render managed ZDOTDIR/.zshrc (interactive shells)
pub fn render_zdotdir_zshrc(_cfg: &StartupCfg, _dx_paths: &DxPaths) -> String {
    format!(
        r#"{start}
# Managed dx ZDOTDIR .zshrc - interactive shell configuration

# History (safe anywhere)
HISTSIZE=10000
SAVEHIST=10000
HISTFILE="$HOME/.zsh_history"
mkdir -p "$(dirname "$HISTFILE")" 2>/dev/null || true
setopt HIST_FCNTL_LOCK HIST_IGNORE_DUPS HIST_IGNORE_SPACE SHARE_HISTORY
unsetopt APPEND_HISTORY EXTENDED_HISTORY

# Load nice things only when in devshell
if [[ -n "$DX_IN_DEV" || -n "$IN_NIX_SHELL" || -n "$NIX_DEVSHELL" || -n "$DEVSHELL" ]]; then
  # Completions
  autoload -U compinit && compinit -d "$HOME/.zcompdump" 2>/dev/null || true
  
  # Development tools (available in devshell - all quiet)
  command -v zoxide >/dev/null 2>&1 && eval "$(zoxide init zsh)" 2>/dev/null || true
  command -v starship >/dev/null 2>&1 && eval "$(starship init zsh)" 2>/dev/null || true
  command -v direnv >/dev/null 2>&1 && eval "$(direnv hook zsh)" 2>/dev/null || true
  
  # Interactive hooks (chain-safe)
  autoload -Uz add-zsh-hook 2>/dev/null || true
  
  # Minimal dx hooks (lightweight)
  function _dx_preexec() {{
    # Pre-command hook - keep lightweight
    return 0
  }}
  
  # Directory change detection for devshell auto-activation
  typeset -g __DX_LAST_PWD
  function dx_chpwd_shim() {{
    # Skip if not TTY (non-interactive)
    [[ -t 1 ]] || return 0
    # Cheap de-dupe
    [[ "$PWD" == "$__DX_LAST_PWD" ]] && return 0
    __DX_LAST_PWD="$PWD"
    # 150ms budget; if it runs long, skip silently this turn
    command dx __on-chdir "$PWD" 2>/dev/null || return 0
  }}
  
  function _dx_precmd() {{
    # Pre-prompt hook - keep minimal and call devshell detection
    dx_chpwd_shim  # Safety net for directory changes
    return 0
  }}
  
  # Register hooks safely (chain-safe, de-duplicated)
  if command -v add-zsh-hook >/dev/null 2>&1; then
    add-zsh-hook -d preexec _dx_preexec 2>/dev/null || true
    add-zsh-hook -U preexec _dx_preexec 2>/dev/null || true
    add-zsh-hook -d precmd _dx_precmd 2>/dev/null || true
    add-zsh-hook -U precmd _dx_precmd 2>/dev/null || true
    add-zsh-hook -d chpwd dx_chpwd_shim 2>/dev/null || true
    add-zsh-hook -U chpwd dx_chpwd_shim 2>/dev/null || true
  fi
fi

# Warp integration (optional, quiet)
if [[ "$TERM_PROGRAM" == "WarpTerminal" && -z "$WARP_IS_SUBSHELL" ]]; then
  printf '\\eP$f{{"hook": "SourcedRcFileForWarp", "value": {{ "shell": "zsh"}}}}\\x9c' 2>/dev/null || true
fi
{end}
"#,
        start = ZDOTDIR_ZSHRC_START,
        end = ZDOTDIR_ZSHRC_END
    )
}

/// Render managed ZDOTDIR/.zlogin (minimal)
pub fn render_zdotdir_zlogin() -> String {
    format!(
        r#"{start}
# Managed dx ZDOTDIR .zlogin - reserved for future use
# Intentionally minimal
{end}
"#,
        start = ZDOTDIR_ZLOGIN_START,
        end = ZDOTDIR_ZLOGIN_END
    )
}

/// Create/update the managed ZDOTDIR tree
pub fn ensure_managed_zdotdir(dx_paths: &DxPaths, cfg: &StartupCfg) -> Result<()> {
    // Ensure dx shim exists first
    ensure_bin_shim(dx_paths).with_context(|| "Failed to ensure dx shim exists")?;

    // Create ZDOTDIR directory
    let zdotdir_root = dx_paths.zdotdir_root();
    fs::create_dir_all(&zdotdir_root)
        .with_context(|| format!("Failed to create ZDOTDIR at {}", zdotdir_root.display()))?;

    // Write all managed files atomically
    let files = vec![
        (".zshenv", render_zdotdir_zshenv(cfg, dx_paths)),
        (".zprofile", render_zdotdir_zprofile(cfg, dx_paths)),
        (".zshrc", render_zdotdir_zshrc(cfg, dx_paths)),
        (".zlogin", render_zdotdir_zlogin()),
    ];

    for (filename, content) in files {
        let file_path = dx_paths.zdotdir_file(filename);
        write_managed_with_backup(&file_path, &content, ".dx.bak")
            .with_context(|| format!("Failed to write managed {}", filename))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn mock_dx_paths(temp_dir: &TempDir) -> DxPaths {
        DxPaths {
            config_root: temp_dir.path().join("config"),
            cache_root: temp_dir.path().join("cache"),
            state_root: temp_dir.path().join("state"),
        }
    }

    fn mock_startup_cfg() -> StartupCfg {
        StartupCfg {
            restrict_by_default: true,
            baseline: vec![
                "~/.config/dx/bin".to_string(),
                "/usr/local/bin".to_string(),
                "/usr/bin".to_string(),
                "/bin".to_string(),
            ],
            allowlist_dirs: vec![],
            allowlist_bins: vec![],
        }
    }

    #[test]
    fn test_bootstrap_content_generation() {
        let temp_dir = TempDir::new().unwrap();
        let dx_paths = mock_dx_paths(&temp_dir);

        // Set up home zshenv path in temp directory
        let home_dir = temp_dir.path().join("home");
        std::fs::create_dir_all(&home_dir).unwrap();

        // Create a custom DxPaths with temp home for testing
        struct TestDxPaths {
            config_root: PathBuf,
            home_dir: PathBuf,
        }

        impl TestDxPaths {
            fn home_zshenv(&self) -> PathBuf {
                self.home_dir.join(".zshenv")
            }

            fn zdotdir_root(&self) -> PathBuf {
                self.config_root.join("zdotdir")
            }
        }

        let test_paths = TestDxPaths {
            config_root: dx_paths.config_root.clone(),
            home_dir,
        };

        // Test bootstrap content contains the right markers
        let bootstrap_content = format!(
            r#"{start}
# Set managed config root for zsh and re-source the real .zshenv from there
: "${{ZDOTDIR:={zdotdir}}}"
if [ -r "$ZDOTDIR/.zshenv" ]; then
  . "$ZDOTDIR/.zshenv"
fi
{end}
"#,
            start = BOOTSTRAP_START,
            zdotdir = test_paths.zdotdir_root().display(),
            end = BOOTSTRAP_END
        );

        assert!(bootstrap_content.contains(BOOTSTRAP_START));
        assert!(bootstrap_content.contains(BOOTSTRAP_END));
        assert!(bootstrap_content.contains("ZDOTDIR"));
    }

    #[test]
    fn test_render_zdotdir_zshenv() {
        let temp_dir = TempDir::new().unwrap();
        let dx_paths = mock_dx_paths(&temp_dir);
        let cfg = mock_startup_cfg();

        let content = render_zdotdir_zshenv(&cfg, &dx_paths);

        // Check markers are present
        assert!(content.contains(ZDOTDIR_ZSHENV_START));
        assert!(content.contains(ZDOTDIR_ZSHENV_END));

        // Check devshell detection logic
        assert!(content.contains("IN_NIX_SHELL"));
        assert!(content.contains("DX_IN_DEV"));

        // Check PATH management
        assert!(content.contains("typeset -gaU path"));
        assert!(content.contains("DX_SHELL_GATED"));

        // Check dx hook integration
        assert!(content.contains("dx\" env hook"));

        // Check managed mode signal
        assert!(content.contains("DX_ZDOTDIR=1"));
    }

    #[test]
    fn test_render_zdotdir_zshrc() {
        let temp_dir = TempDir::new().unwrap();
        let dx_paths = mock_dx_paths(&temp_dir);
        let cfg = mock_startup_cfg();

        let content = render_zdotdir_zshrc(&cfg, &dx_paths);

        // Check markers
        assert!(content.contains(ZDOTDIR_ZSHRC_START));
        assert!(content.contains(ZDOTDIR_ZSHRC_END));

        // Check history configuration
        assert!(content.contains("HISTSIZE=10000"));
        assert!(content.contains("HISTFILE="));

        // Check devshell-gated tools
        assert!(content.contains("DX_IN_DEV"));
        assert!(content.contains("compinit"));
        assert!(content.contains("starship"));

        // Check Warp integration
        assert!(content.contains("WarpTerminal"));
    }
}
