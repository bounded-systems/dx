use crate::git::GitStatus;
use crate::scopes::shell::{restore_line, Run};
use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::{fs, path::Path, process::Command};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildBackend {
    Auto,
    NixPkgOrApp,     // Nix package/app (.#dx)
    Just,            // Just recipe
    CargoInDevShell, // Cargo in devShell (fallback)
}

/// Result of backend auto-detection with reason
pub struct DetectResult {
    pub backend: BuildBackend,
    pub reason: String,
}

#[derive(Clone, Debug)]
pub struct BuildOpts {
    pub backend: BuildBackend,
    pub release: bool,
    pub verbose: bool,
    pub dry_run: bool,
    pub wip: bool,           // Auto-stash for WIP builds
    pub strict: bool,        // Fail if git tree is dirty
    pub allow_foreign: bool, // Allow foreign cargo (non-Nix)
}

impl Default for BuildOpts {
    fn default() -> Self {
        Self {
            backend: BuildBackend::Auto,
            release: false,
            verbose: false,
            dry_run: false,
            wip: false,
            strict: false,
            allow_foreign: false,
        }
    }
}

/// Build provenance metadata
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildProvenance {
    pub timestamp: DateTime<Utc>,
    pub backend: String,
    pub options: ProvenanceOptions,
    pub git_status: Option<GitStatus>,
    pub environment: HashMap<String, String>,
    pub build_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvenanceOptions {
    pub release: bool,
    pub backend_reason: String,
    pub flags: Vec<String>,
}

impl BuildProvenance {
    /// Create a human-readable summary
    pub fn human_summary(&self) -> String {
        let mut lines = vec![
            format!(
                "Build completed at {}",
                self.timestamp.format("%Y-%m-%d %H:%M:%S UTC")
            ),
            format!(
                "Backend: {} ({})",
                self.backend, self.options.backend_reason
            ),
            format!("Build ID: {}", self.build_id),
        ];

        if !self.options.flags.is_empty() {
            lines.push(format!("Flags: {}", self.options.flags.join(", ")));
        }

        if let Some(ref git) = self.git_status {
            lines.push(format!("Git: {}", git.summary()));
        }

        lines.join("\n")
    }
}

pub fn build_dx(opts: BuildOpts) -> Result<()> {
    // Get initial git status for provenance tracking
    let git_status = GitStatus::check(None).ok();

    // Not from `git_status`: that needs a git in the default Nix profile, and without one
    // --strict would pass over unsaved work in silence.
    if opts.strict && is_git_dirty()? {
        bail!(
            "Git tree is dirty (strict mode). Options:\n  \
             • Commit changes: git add -A && git commit -m 'WIP'\n  \
             • Remove --strict flag\n  \
             • Use --wip to auto-stash"
        );
    }

    // Handle git state based on options and cleanliness
    if let Some(ref git) = git_status {
        if !opts.wip && !git.clean && opts.verbose {
            eprintln!("dx: Warning - building with dirty git tree");
            eprintln!("dx: {}", git.summary());
        }
    }

    // Not from `git_status` either, for the same reason.
    let stash_id = if opts.wip && is_git_dirty()? {
        auto_stash_before_build(&opts)?
    } else {
        None
    };

    let build_result = build_with_backend(opts, git_status);

    // Bring the work back however the build ended
    if let Some(id) = stash_id {
        let restored = restore_stash(&id);
        return build_result.and(restored);
    }

    build_result
}

fn build_with_backend(opts: BuildOpts, git_status: Option<GitStatus>) -> Result<()> {
    let start_time = Utc::now();

    // Detect backend based on options and environment
    let detection = match opts.backend {
        BuildBackend::NixPkgOrApp => DetectResult {
            backend: BuildBackend::NixPkgOrApp,
            reason: "explicit backend selection: nix".into(),
        },
        BuildBackend::Just => DetectResult {
            backend: BuildBackend::Just,
            reason: "explicit backend selection: just".into(),
        },
        BuildBackend::CargoInDevShell => DetectResult {
            backend: BuildBackend::CargoInDevShell,
            reason: "explicit backend selection: cargo".into(),
        },
        BuildBackend::Auto => detect_backend_auto()?,
    };

    // Use detected backend
    let chosen = detection.backend;

    if opts.verbose {
        eprintln!("dx: Using {:?} backend", chosen);
        eprintln!("dx: {}", detection.reason);
    }

    // Perform the actual build
    let build_result = match chosen {
        BuildBackend::NixPkgOrApp => build_via_nix(&opts),
        BuildBackend::Just => build_via_just(&opts),
        BuildBackend::CargoInDevShell => build_via_dev_shell(&opts),
        BuildBackend::Auto => unreachable!(), // Auto is always resolved to a concrete backend
    };

    // Generate build provenance if the build was successful
    if build_result.is_ok() && !opts.dry_run {
        let provenance = create_build_provenance(
            start_time,
            chosen,
            &detection.reason,
            &opts,
            git_status.clone(),
        );

        if let Err(e) = save_build_provenance(&provenance) {
            if opts.verbose {
                eprintln!("dx: Warning - failed to save build provenance: {}", e);
            }
        } else if opts.verbose {
            eprintln!("dx: Build provenance saved (ID: {})", provenance.build_id);
        }

        // Print human-readable provenance summary
        if opts.verbose {
            eprintln!("\n--- Build Provenance ---");
            eprintln!("{}", provenance.human_summary());
            eprintln!("--- End Provenance ---\n");
        }
    }

    build_result
}

fn run(mut cmd: Command, opts: &BuildOpts) -> Result<()> {
    if opts.verbose {
        eprintln!("+ {:?}", cmd);
    }
    if opts.dry_run {
        return Ok(());
    }
    let status = cmd.status().context("failed to spawn command")?;
    if !status.success() {
        bail!("command failed with status {}", status);
    }
    Ok(())
}

fn build_via_nix(opts: &BuildOpts) -> Result<()> {
    if !Path::new("flake.nix").exists() {
        bail!("flake.nix not found; cannot use nix backend");
    }

    // Check if .#dx package exists
    if !has_nix_package_dx()? {
        bail!("flake.nix exists but no outputs.packages.{{system}}.dx found");
    }

    let mut cmd = Command::new("nix");
    cmd.args([
        "build",
        ".#dx",
        "--accept-flake-config",
        "--print-out-paths",
    ]);

    if !opts.verbose {
        cmd.arg("--quiet");
    }

    run(cmd, opts)
}

fn build_via_just(opts: &BuildOpts) -> Result<()> {
    // Prefer `just dx`, else `just build-dx`
    let recipe = if has_recipe("dx") {
        "dx"
    } else if has_recipe("build-dx") {
        "build-dx"
    } else {
        bail!("Justfile found, but no `dx` or `build-dx` recipe");
    };

    let mut cmd = Command::new("just");
    cmd.arg(recipe);

    if opts.release {
        cmd.env("RELEASE", "true");
    }
    if opts.verbose {
        cmd.arg("--verbose");
    }

    run(cmd, opts)
}

fn has_recipe(name: &str) -> bool {
    // Check both Justfile and justfile
    let paths = ["Justfile", "justfile"];

    for path in &paths {
        if let Ok(content) = fs::read_to_string(path) {
            // Look for recipe definition (starts with name followed by colon)
            let pattern = format!("{}:", name);
            if content.lines().any(|line| {
                let trimmed = line.trim_start();
                trimmed.starts_with(&pattern)
                    && !trimmed
                        .trim_start_matches(&pattern)
                        .trim_start()
                        .starts_with(':')
            }) {
                return true;
            }
        }
    }
    false
}

fn build_via_dev_shell(opts: &BuildOpts) -> Result<()> {
    if !Path::new("flake.nix").exists() {
        bail!("No flake.nix; devShell backend requires a flake");
    }

    // Validate cargo is from Nix store before proceeding
    validate_cargo_in_nix(opts.allow_foreign)?;

    // Use devShell and run cargo inside it. Still deterministic.
    let mut cmd = Command::new("nix");
    cmd.args(["develop", ".#"]);
    cmd.arg("--accept-flake-config");

    if !opts.verbose {
        cmd.arg("--quiet");
    }

    // Propagate the allow_foreign setting to the subprocess
    if opts.allow_foreign {
        cmd.env("DX_ALLOW_FOREIGN_CARGO", "1");
    }

    cmd.arg("--command").arg("cargo").arg("build");

    if opts.release {
        cmd.arg("--release");
    }

    cmd.args(["--bin", "dx"]);

    run(cmd, opts)
}

/// Safely check if .#dx package exists (tolerates errors)
fn has_nix_package_dx() -> Result<bool> {
    // Quick check: try to evaluate the package
    match Command::new("nix")
        .args(["eval", ".#dx.type", "--json", "--quiet"])
        .output()
    {
        Ok(output) => Ok(output.status.success()),
        Err(_) => {
            // Fallback to basic check without .type (less precise but more compatible)
            match Command::new("nix")
                .args(["eval", ".#dx", "--json", "--quiet"])
                .output()
            {
                Ok(output) => Ok(output.status.success()),
                Err(_) => Ok(false), // Tolerate failures
            }
        }
    }
}

/// Check if .#apps.dx app exists (tolerates errors)
fn has_nix_app_dx() -> Result<bool> {
    match Command::new("nix")
        .args([
            "eval",
            ".#apps.${builtins.currentSystem}.dx.type",
            "--json",
            "--quiet",
        ])
        .output()
    {
        Ok(output) => Ok(output.status.success()),
        Err(_) => Ok(false), // Tolerate failures
    }
}

/// Auto-detect the best backend to use based on repo state
fn detect_backend_auto() -> Result<DetectResult> {
    let has_flake = Path::new("flake.nix").exists();
    let has_just = Path::new("Justfile").exists() || Path::new("justfile").exists();

    // 1. First choice: Nix package/app (.#dx)
    if has_flake && has_nix_package_dx()? {
        return Ok(DetectResult {
            backend: BuildBackend::NixPkgOrApp,
            reason: "flake exports .#dx package/app".into(),
        });
    }

    // Also try .#apps.${system}.dx as alternative
    if has_flake && has_nix_app_dx()? {
        return Ok(DetectResult {
            backend: BuildBackend::NixPkgOrApp,
            reason: "flake exports .#apps.${system}.dx".into(),
        });
    }

    // 2. Second choice: Just recipe (dx or build-dx)
    if has_just && has_recipe("dx") {
        return Ok(DetectResult {
            backend: BuildBackend::Just,
            reason: "Justfile has 'dx' recipe".into(),
        });
    }

    if has_just && has_recipe("build-dx") {
        return Ok(DetectResult {
            backend: BuildBackend::Just,
            reason: "Justfile has 'build-dx' recipe".into(),
        });
    }

    // 3. Third choice: Cargo inside devShell (fallback if flake exists)
    if has_flake {
        return Ok(DetectResult {
            backend: BuildBackend::CargoInDevShell,
            reason: "fallback: using cargo inside nix develop (flake.nix exists)".into(),
        });
    }

    // 4. No viable backend found
    bail!("No build backend available. Need one of: flake.nix with .#dx package/app, Justfile with dx/build-dx recipe, or flake.nix with devShell")
}

// Provenance helpers

fn create_build_provenance(
    timestamp: DateTime<Utc>,
    backend: BuildBackend,
    backend_reason: &str,
    opts: &BuildOpts,
    git_status: Option<GitStatus>,
) -> BuildProvenance {
    let backend_str = format!("{:?}", backend);

    let mut flags = Vec::new();
    if opts.release {
        flags.push("--release".to_string());
    }
    if opts.verbose {
        flags.push("--verbose".to_string());
    }
    if opts.wip {
        flags.push("--wip".to_string());
    }
    if opts.strict {
        flags.push("--strict".to_string());
    }

    let mut environment = HashMap::new();

    // Capture relevant environment variables
    for var in ["NIX_BUILD_TOP", "IN_NIX_SHELL", "NIXPKGS_CONFIG", "SYSTEM"] {
        if let Ok(value) = std::env::var(var) {
            environment.insert(var.to_string(), value);
        }
    }

    // Generate unique build ID based on timestamp and git state
    let build_id = if let Some(ref git) = git_status {
        format!(
            "{}-{}",
            timestamp.format("%Y%m%d%H%M%S"),
            &git.commit[..8.min(git.commit.len())]
        )
    } else {
        format!("{}-nogit", timestamp.format("%Y%m%d%H%M%S"))
    };

    BuildProvenance {
        timestamp,
        backend: backend_str,
        options: ProvenanceOptions {
            release: opts.release,
            backend_reason: backend_reason.to_string(),
            flags,
        },
        git_status,
        environment,
        build_id,
    }
}

fn save_build_provenance(provenance: &BuildProvenance) -> Result<()> {
    // Save to .dx/build-provenance.json in the current directory
    let dx_dir = Path::new(".dx");
    if !dx_dir.exists() {
        fs::create_dir_all(dx_dir).context("failed to create .dx directory")?;
    }

    let provenance_file = dx_dir.join("build-provenance.json");
    let json =
        serde_json::to_string_pretty(provenance).context("failed to serialize build provenance")?;

    fs::write(&provenance_file, json).context("failed to write build provenance file")?;

    Ok(())
}

// Git workflow helpers

fn is_git_dirty() -> Result<bool> {
    const CANNOT_SAY: &str = "dx did not build: git could not say whether work is unsaved";
    let output = Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all"])
        .output()
        .context(CANNOT_SAY)?;

    // A git that fails prints no changes, which would read as a clean tree
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("{CANNOT_SAY}: {}", stderr.trim_end());
    }

    Ok(!output.stdout.is_empty())
}

fn ensure_clean_git(opts: &BuildOpts) -> Result<()> {
    if is_git_dirty()? {
        bail!(
            "Git tree is dirty. Options:\n  \
             • Commit changes: git add -A && git commit -m 'WIP'\n  \
             • Build with WIP mode: dx build dx --wip\n  \
             • Stash changes: git stash --include-untracked"
        );
    }
    Ok(())
}

/// Stash the uncommitted work and return the stash's id, or `None` in a dry run
fn auto_stash_before_build(opts: &BuildOpts) -> Result<Option<String>> {
    if opts.verbose {
        eprintln!("dx: Auto-stashing dirty tree before build");
    }

    if opts.dry_run {
        return Ok(None);
    }

    // The build sees what is staged. Git could not put later changes to the same file back
    // on top of that without a conflict, so refuse before anything is touched.
    let output = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .context("failed to check git status")?;
    let status = String::from_utf8_lossy(&output.stdout);
    let staged_and_changed: Vec<&str> = status
        .lines()
        .filter(|line| !line.starts_with([' ', '?']) && line.as_bytes().get(1) != Some(&b' '))
        .collect();
    if !staged_and_changed.is_empty() {
        bail!(
            "dx did not build, and changed nothing: these files are staged and then changed again.\n  \
             {}\nStage the later changes too (git add), or commit, then run this again.",
            staged_and_changed.join("\n  ")
        );
    }

    let message = format!(
        "dx-auto-stash-build-{}-{}",
        Utc::now().timestamp(),
        std::process::id()
    );
    let stash_id = Run::git_stash(&message, &["--keep-index"])?;

    eprintln!("dx: Uncommitted changes stashed as: {message}");
    eprintln!("dx: They come back after the build. If it is interrupted, bring them back with:");
    eprintln!("  {}", restore_line(&stash_id));
    Ok(Some(stash_id))
}

fn restore_stash(stash_id: &str) -> Result<()> {
    let output = Command::new("git")
        .args(["stash", "apply", "--index", stash_id])
        .output()
        .context("failed to restore stash")?;

    if output.status.success() {
        eprintln!("dx: Your changes are back. A copy stays in the stash list.");
        return Ok(());
    }

    eprintln!("{}", String::from_utf8_lossy(&output.stderr).trim_end());
    eprintln!("dx: Git could not put all your changes back. They are safe in the stash.");
    eprintln!("dx: Move or commit the files Git names above, then run:");
    eprintln!("  {}", restore_line(stash_id));
    bail!("your changes are still in the stash; the lines above say how to bring them back")
}

// Cargo path validation helpers

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ForeignKind {
    Brew,            // Homebrew installation
    RustupShim,      // ~/.cargo/bin/cargo (rustup shim)
    RustupToolchain, // ~/.rustup/toolchains/.../bin/cargo
    CargoInstall,    // ~/.cargo/bin/cargo (cargo-installed tool)
    System,          // System package manager (/usr/bin, /bin)
    Unknown,         // Other foreign location
}

#[derive(Debug)]
struct ForeignCargo {
    raw: std::path::PathBuf,
    canon: std::path::PathBuf,
    kind: ForeignKind,
}

/// Resolve executable in PATH without using external dependencies
fn resolve_executable(bin: &str) -> Option<std::path::PathBuf> {
    let path_env = std::env::var_os("PATH")?;
    let bin_name = if cfg!(windows) {
        format!("{}.exe", bin)
    } else {
        bin.to_string()
    };

    for path_dir in std::env::split_paths(&path_env) {
        let candidate = path_dir.join(&bin_name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Canonicalize path with best effort - return original on failure
fn canonicalize_best_effort(path: &std::path::Path) -> std::path::PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Check if a path points to Nix store (works on canonical paths)
fn path_is_from_nix_store(path: &std::path::Path) -> bool {
    path.to_string_lossy().starts_with("/nix/store/")
}

/// Classify foreign cargo by installation type
fn classify_cargo_path(path: &std::path::Path, home: &std::path::Path) -> ForeignKind {
    let path_str = path.to_string_lossy();
    let home_cargo_bin = home.join(".cargo/bin");
    let home_cargo_str = home_cargo_bin.to_string_lossy();

    if path_str.starts_with("/opt/homebrew/bin/") || path_str.starts_with("/usr/local/bin/") {
        ForeignKind::Brew
    } else if path_str.contains("/.rustup/toolchains/") && path_str.ends_with("/bin/cargo") {
        ForeignKind::RustupToolchain
    } else if path_str.starts_with(&*home_cargo_str) {
        // Check if this is a rustup shim or a cargo-install tool
        // Try to detect rustup shim by checking if `rustup which cargo` points to the same location
        let is_rustup_shim = std::process::Command::new("rustup")
            .args(["which", "cargo"])
            .output()
            .ok()
            .and_then(|output| {
                if output.status.success() {
                    String::from_utf8(output.stdout)
                        .ok()
                        .map(|s| s.trim() == path_str)
                } else {
                    None
                }
            })
            .unwrap_or(false);

        if is_rustup_shim {
            ForeignKind::RustupShim
        } else {
            ForeignKind::CargoInstall
        }
    } else if path_str.starts_with("/usr/bin/") || path_str.starts_with("/bin/") {
        ForeignKind::System
    } else {
        ForeignKind::Unknown
    }
}

/// Detect foreign cargo installation with detailed classification
fn detect_foreign_cargo() -> Option<ForeignCargo> {
    let cargo_path = resolve_executable("cargo")?;
    let canonical_cargo = canonicalize_best_effort(&cargo_path);

    // If it's from Nix store, it's not foreign
    if path_is_from_nix_store(&canonical_cargo) {
        return None;
    }

    // Classify the foreign installation
    let home = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/"));
    let kind = classify_cargo_path(&canonical_cargo, &home);

    Some(ForeignCargo {
        raw: cargo_path,
        canon: canonical_cargo,
        kind,
    })
}

/// Validate that cargo is from Nix store, respecting allow_foreign flag
fn validate_cargo_in_nix(allow_foreign: bool) -> Result<()> {
    // Check environment variable override
    let env_allows_foreign = std::env::var("DX_ALLOW_FOREIGN_CARGO")
        .map(|v| v == "1")
        .unwrap_or(false);

    if allow_foreign || env_allows_foreign {
        return Ok(()); // Skip validation
    }

    if let Some(foreign_cargo) = detect_foreign_cargo() {
        let (source_hint, suggestions) = match foreign_cargo.kind {
            ForeignKind::RustupShim => (
                "rustup shim",
                "Use a Nix-pinned cargo:\n  • Enter nix devshell: nix develop .# -c cargo build --locked --release --bin dx\n  • Or: dx dev enter\n  • Or from within nix develop: dx build dx"
            ),
            ForeignKind::RustupToolchain => (
                "rustup toolchain",
                "Use a Nix-pinned cargo:\n  • Enter nix devshell: nix develop .# -c cargo build --locked --release --bin dx\n  • Or: dx dev enter\n  • Or from within nix develop: dx build dx"
            ),
            ForeignKind::CargoInstall => (
                "cargo-install managed",
                "Use a Nix-pinned cargo:\n  • Enter nix devshell: nix develop .# -c cargo build --locked --release --bin dx\n  • Or: dx dev enter\n  • Or from within nix develop: dx build dx"
            ),
            ForeignKind::Brew => (
                "Homebrew-managed",
                "Use a Nix-pinned cargo:\n  • Enter nix devshell: nix develop .# -c cargo build --locked --release --bin dx\n  • Or: dx dev enter\n  • Or from within nix develop: dx build dx"
            ),
            ForeignKind::System => (
                "system package manager",
                "Use a Nix-pinned cargo:\n  • Enter nix devshell: nix develop .# -c cargo build --locked --release --bin dx\n  • Or: dx dev enter\n  • Or from within nix develop: dx build dx"
            ),
            ForeignKind::Unknown => (
                "foreign",
                "Use a Nix-pinned cargo via devshell:\n  • Enter nix devshell: nix develop .# -c cargo build --locked --release --bin dx\n  • Or: dx dev enter"
            ),
        };

        bail!(
            "Foreign cargo detected:\n\
               raw: {}\n\
               canon: {}\n\
               kind: {:?}\n\n\
             {}\n\n\
             Override for this run: dx build dx --allow-foreign\n\
             Or set: DX_ALLOW_FOREIGN_CARGO=1",
            foreign_cargo.raw.display(),
            foreign_cargo.canon.display(),
            foreign_cargo.kind,
            suggestions
        );
    }

    Ok(()) // Cargo is from Nix or not found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_has_recipe_detection() {
        let temp = TempDir::new().unwrap();
        let justfile_path = temp.path().join("Justfile");

        // Test recipe detection
        fs::write(
            &justfile_path,
            "dx:\n\t@echo 'building dx'\n\nbuild-dx:\n\t@cargo build",
        )
        .unwrap();

        std::env::set_current_dir(temp.path()).unwrap();

        assert!(has_recipe("dx"));
        assert!(has_recipe("build-dx"));
        assert!(!has_recipe("nonexistent"));
    }

    #[test]
    fn test_backend_selection() {
        let opts = BuildOpts::default();

        // Test that Auto backend selection logic works
        assert!(matches!(opts.backend, BuildBackend::Auto));
    }

    #[test]
    fn test_path_is_from_nix_store() {
        use std::path::Path;

        // Test cases that should be accepted (Nix store paths)
        assert!(path_is_from_nix_store(Path::new(
            "/nix/store/abcd-cargo-1.78.0/bin/cargo"
        )));
        assert!(path_is_from_nix_store(Path::new(
            "/nix/store/xyz123-rust-1.70.0/bin/cargo"
        )));
        assert!(path_is_from_nix_store(Path::new(
            "/nix/store/hash-package/bin/cargo"
        )));

        // Test cases that should be rejected (foreign paths)
        assert!(!path_is_from_nix_store(Path::new(
            "/Users/bobby/.cargo/bin/cargo"
        )));
        assert!(!path_is_from_nix_store(Path::new("/usr/local/bin/cargo")));
        assert!(!path_is_from_nix_store(Path::new(
            "/opt/homebrew/bin/cargo"
        )));
        assert!(!path_is_from_nix_store(Path::new("/usr/bin/cargo")));
        assert!(!path_is_from_nix_store(Path::new("/bin/cargo")));
        assert!(!path_is_from_nix_store(Path::new(
            "/home/user/.rustup/toolchains/stable/bin/cargo"
        )));

        // Test edge cases
        assert!(!path_is_from_nix_store(Path::new(
            "/some/path/nix/store/cargo"
        ))); // Contains but doesn't start with
        assert!(!path_is_from_nix_store(Path::new("nix/store/cargo"))); // Relative path
        assert!(!path_is_from_nix_store(Path::new(""))); // Empty path
    }

    #[test]
    fn test_classify_cargo_path() {
        use std::path::Path;

        let home = Path::new("/Users/bobby");

        // Test Homebrew detection
        assert_eq!(
            classify_cargo_path(Path::new("/opt/homebrew/bin/cargo"), home),
            ForeignKind::Brew
        );
        assert_eq!(
            classify_cargo_path(Path::new("/usr/local/bin/cargo"), home),
            ForeignKind::Brew
        );

        // Test rustup toolchain detection
        assert_eq!(
            classify_cargo_path(
                Path::new("/Users/bobby/.rustup/toolchains/stable-aarch64-apple-darwin/bin/cargo"),
                home
            ),
            ForeignKind::RustupToolchain
        );

        // Test system package detection
        assert_eq!(
            classify_cargo_path(Path::new("/usr/bin/cargo"), home),
            ForeignKind::System
        );
        assert_eq!(
            classify_cargo_path(Path::new("/bin/cargo"), home),
            ForeignKind::System
        );

        // Test unknown classification
        assert_eq!(
            classify_cargo_path(Path::new("/opt/other/bin/cargo"), home),
            ForeignKind::Unknown
        );
    }
}
