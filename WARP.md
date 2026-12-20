# WARP.md

This file provides guidance to WARP (warp.dev) when working with code in this repository.

# dx Workspace Guide

A deterministic development experience CLI built with Rust and Nix — scope-based verbs for building, running, and checking development environments across Host/Shell/Container/Pod/Tool contexts.

## 🚀 Quickstart

### Prerequisites
- **Nix** with flakes support ([Determinate Systems installer](https://install.determinate.systems/nix) recommended)
- **direnv** (configured for quiet operation, installed via Nix)
- **Docker/Podman** (prefer Nix-installed versions: `devmod`, `podman`, `docker`)

### First Run

```bash
# Enter development shell (quiet by design)
direnv allow
# or: nix develop .#

# Verify installation
dx --version
dx check self --json

# Top 3 dx commands (build, run, check)
dx build dx --backend auto --release
dx run shell --pure
dx check host --json
```

### Offline Reproducibility Test

```bash
# Prove hermetic build capability
NIX_OFFLINE=1 nix flake check --accept-flake-config --no-build-output
dx check flake --offline --quiet
```

## 📦 Essential Commands

### Build Commands

```bash
# Nix-first (recommended)
nix build .#dx --accept-flake-config
nix flake check --accept-flake-config --no-build-output --print-build-logs

# dx multi-backend builds
dx build dx --backend auto             # Auto-detect: nix > just > cargo-in-devShell
dx build dx --backend nix --release    # Force Nix package/app (.#dx)
dx build dx --backend cargo --verbose  # Cargo inside nix develop
dx build dx --dry-run                  # Show what would be done
dx build dx --wip                      # Auto-stash dirty git tree
dx build dx --strict                   # Fail if git tree is dirty

# DevShell + Cargo (Rust-first inside Nix)
nix develop .# -c cargo build --locked --bin dx
nix develop .# -c cargo clippy --workspace --all-targets -- -D warnings
```

### Run Commands

```bash
# Development shells
dx run shell --pure                    # Enter pure devshell 
dx run shell                           # Enter default (impure) devshell
dx run shell -- cargo test            # Run command in shell context
dx run shell --warpify                 # Force Warp terminal integration

# Tool routing
dx run tool cargo test                 # Route cargo via dx
dx run tool cargo clippy -- -D warnings
dx run tool just build                 # Route just via dx

# Container/Pod execution
dx run pod --pure                      # Enter pure development pod
dx run container up --detach           # Start containers in background
```

### Check Commands

```bash
# Core validation
dx check self --json                   # Self-diagnostic with JSON output
dx check host --json                  # Validate host environment
dx check flake --offline --quiet       # Offline flake validation

# Router and discovery
dx check router --explain cargo        # Explain routing for cargo
dx check router --json                # Router status (may show implementation note)

# Doctor diagnostics  
dx check doctor shell-routing          # Preview shell routing
dx check doctor pod-routing            # Preview pod routing

# Devshell management
dx devshell detect --json             # Find available devshells
dx devshell status --json             # Current devshell status
```

### Testing & Validation

```bash
# Primary test suite
cargo test --workspace --all-targets --no-fail-fast
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets -- -D warnings

# Comprehensive validation (authoritative)
nix flake check --accept-flake-config --no-build-output --print-build-logs

# Local CI pipeline (current shell-based, planning Rust replacement)
./scripts/dx-local-ci.sh              # Full build > install > smoke > provenance

# End-to-end validation (legacy)
./archive/dx-validate.sh              # CLI integration checks
```

## 🏗️ Workspace & Binaries

This is a multi-binary Rust workspace with distinct roles:

### Core Binaries

- **`dx`**: Main CLI for deterministic dev environments
  - Scope-based verbs: `build`, `run`, `check`, `config`, `devshell`, `doctor`, `flake`
  - Router and tool discovery integration
  - Build provenance tracking
  - Exit codes: 0 (ok), 10 (warn), 20 (violation)

- **`dx-check`**: Validation and audit companion
  - Host/Shell/Container/Pod invariant checks
  - Environment compliance verification
  - SARIF output support

- **`dx-provenance`**: Build provenance utilities
  - Record build metadata and git state
  - Generate human-readable build summaries
  - Track backend selection and flags

- **`dx-installer`**: Bootstrapping and installation
  - Hermetic Rust-based installer (replacing shell scripts)
  - XDG-compliant directory setup
  - PATH guard integration

- **`dxctl`**: Administrative and control operations
  - Legacy compatibility interface
  - System-level configuration management

All binaries are compiled via Nix (crane) with consistent Rust toolchain (fenix).

## 🏛️ Architecture Overview

### CLI Design Pattern

Built with `clap` following a **verb + scope** pattern:

```
dx <VERB> <SCOPE> [OPTIONS] [ARGS]
```

**Main Verbs:**
- `config`: Manage dx configuration
- `check`: Validate invariants and determinism  
- `build`: Produce artifacts deterministically
- `run`: Execute within scope contexts
- `devshell`: Manage development shell lifecycle
- `doctor`: Diagnostic and preview tools
- `flake`: Nix flake management helpers

**Scopes (for check/build/run):**
- `host`: Host environment (PATH, shims, router)
- `shell`: Development shells (nix-shell, devShell)
- `container`: Containerized environments (Docker, OCI)
- `pod`: Containerized devShells (flake-based pods)
- `tool`: Tool routing and execution

### Exit Codes & Error Handling

```rust
pub enum DxExit {
    Ok = 0,        // Success
    Warn = 10,     // Warning (degraded but functional)
    Violation = 20, // Critical issue (blocking)
}
```

Commands implement `Executable` trait returning typed exit codes for precise CI integration.

### Router & Doctor Integration

- **Router**: Tool discovery and routing (`RouterManager::handle_explain`)
- **Doctor**: Preview and validation of routing decisions
- **Command mapping**: Dynamic discovery of available dx extensions and commands

## 🔧 Build System (Nix-First)

### Backend Auto-Detection Priority

1. **Nix Package/App** (`.#dx` or `.#apps.${system}.dx`)
2. **Just Recipe** (`dx` or `build-dx` in Justfile/justfile) 
3. **Cargo in DevShell** (fallback: `nix develop .# -c cargo build`)
4. **Error** if none available

### Key Technologies

- **fenix**: Pinned, deterministic Rust toolchain (no rustup)
- **crane**: Offline-capable cargo builds with dependency caching
- **Nix flakes**: Reproducible environment definition and lock files

### Build Flags

```bash
# Git state handling
--strict      # Fail if git tree is dirty
--wip         # Auto-stash dirty tree before build, restore after
--dry-run     # Show planned commands without execution

# Backend selection
--backend auto|nix|just|cargo    # Force specific backend
--allow-foreign                  # Allow non-Nix cargo (NOT RECOMMENDED)

# Output control
--release     # Release mode builds
--verbose     # Show detailed command execution
--quiet       # Suppress non-essential output
```

### Offline Reproducibility

```bash
# Prove builds work without network
NIX_OFFLINE=1 nix build .#dx --accept-flake-config
NIX_OFFLINE=1 nix flake check --accept-flake-config

# dx-level offline validation
dx check flake --offline --quiet
```

## 🧪 Testing & Validation

### Test Suite Hierarchy

1. **Nix Flake Checks** (authoritative)
   ```bash
   nix flake check --accept-flake-config --no-build-output --print-build-logs
   ```

2. **Cargo Tests** (Rust workspace)
   ```bash
   cargo test --workspace --all-targets --no-fail-fast
   ```

3. **Linting** (warnings as errors)
   ```bash
   RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets -- -D warnings
   cargo fmt --all -- --check
   ```

4. **Local CI Pipeline**
   ```bash
   ./scripts/dx-local-ci.sh   # Flake check > build > install > smoke tests
   ```

### Validation Scripts

- **`scripts/dx-local-ci.sh`**: Complete build → install → test cycle (shell-based, planning Rust replacement)
- **`archive/dx-validate.sh`**: Legacy CLI integration tests (consider Rust migration)

### Router & Doctor Validation

```bash
# Tool routing validation
dx check router --explain cargo
dx check router --explain git

# Development environment previews
dx check doctor shell-routing
dx check doctor pod-routing
```

## 🔄 Development Control Loop

Integration with broader development toolchain following user preferences:

### Cursor Rules & AI Context

- Cursor rules and `.rgitignore` for scope/style enforcement
- Shared prompt templates and schema for AI context consistency
- Exclude Cursor and rgitignore files from git tracking (global gitignore)

### PR Template & CI Gates

- PR template with scope validation checklist
- CI gate validating WARP.md examples (dry-run where possible)
- Branch-aware Guardian scope integration

### Guardian Patch Apply

- Hardened Guardian patch apply script
- Scope validation before applying patches
- Integration with dx provenance tracking

### SplitSmart Workflows

- One-pager checklist for SplitSmart non-partnered workflows
- Aligned with branch-aware Guardian scope policies

## 🌐 Environment & PATH Policy

### PATH Guard (Strict Enforcement)

**Allowed Paths Only:**
- `~/.dx/bin` (dx-managed tools)
- `/bin` (essential system tools)

**Excluded Paths:**
- `/usr/bin`, `/usr/local/bin`, `/usr/sbin`, `/sbin` (non-deterministic)
- Homebrew paths (unless explicitly needed for GUI-only tools)

```bash
# Example conformant PATH
export PATH="$HOME/.dx/bin:/bin"
```

### Nix-First Toolchain

**Development Tools** (via Nix):
- `devmod`, `podman`, `docker` (container runtimes)
- `git`, `gh` (version control, GitHub CLI extensions in Rust)
- Language toolchains via devShell

### Shell Integration

- **Single dx env hook** in shell RC files (avoid duplicates)
- **Quiet direnv and nix-shell** (minimal output, maximum focus)
- **XDG directories**: `~/.config/dx`, `~/.cache/dx`, `~/.local/state/dx`
- **Configuration**: `startup.toml` with `restrict_by_default = true`

## 📝 Git Conventions & Build Provenance

### Git State Handling

```bash
# Development (relaxed)
dx build dx --wip                    # Auto-stash dirty tree

# CI/Production (strict)
dx build dx --strict                 # Fail on dirty tree

# Preview only
dx build dx --dry-run               # Show commands without execution
```

### Build Provenance

Automatic tracking of successful builds with:

```rust
pub struct BuildProvenance {
    pub timestamp: DateTime<Utc>,
    pub backend: String,            // "nix", "just", "cargo-in-devShell"
    pub options: ProvenanceOptions, // flags, backend_reason
    pub git_status: Option<GitStatus>, // commit, clean, branch
    pub environment: HashMap<String, String>,
    pub build_id: String,           // unique identifier
}
```

### Git Integration

- Always use `git --no-pager` in scripts for consistent output
- Commit message conventions aligned with scope validation
- WIP vs production build separation

## 🔍 Troubleshooting

### Common Build Issues

**"No build backend available"**
```bash
# Ensure you have one of:
ls flake.nix                      # For nix backend
ls Justfile justfile              # For just backend  
ls Cargo.toml && ls flake.nix     # For cargo-in-devShell fallback
```

**"Nix backend error: .#dx package not found"**
```bash
# Verify package exists
nix eval .#dx.type --json --quiet

# Check available packages
nix flake show | grep packages

# Try alternative backend
dx build dx --backend just
dx build dx --backend cargo
```

**"Router JSON not implemented warning"**
- This is expected for some router status commands
- Use `dx check router --explain TOOL` for specific tool routing
- Prefer router index status over JSON output currently

### PATH Issues

**"Command not found in strict PATH"**
```bash
# Check current PATH
echo $PATH

# Verify dx PATH guard
dx path print
dx path doctor

# Re-enter devshell to fix
direnv reload
# or: nix develop .#
```

**"Foreign tool detected"**
- Ensure using Nix-installed versions of development tools
- Check devShell includes required tools
- Use `--allow-foreign` only as last resort (not recommended)

### Git State Issues

**"Git tree is dirty (strict mode)"**
```bash
# Options (choose one):
git add -A && git commit -m "WIP: current changes"
git stash push -m "Building"
dx build dx --wip                 # Auto-stash
dx build dx --backend cargo       # Remove --strict
```

### Offline Build Failures

**"Offline build failed (expected on first run)"**
```bash
# Warm up cache first
nix build .#dx --accept-flake-config
nix flake check --accept-flake-config

# Then test offline
NIX_OFFLINE=1 nix build .#dx --accept-flake-config
```

## 📋 Command Cheat Sheet

### Daily Workflow
```bash
# Enter workspace (quiet)
direnv allow

# Quick validation
dx --version
dx check self --json

# Build (release)
dx build dx --backend auto --release

# Test (comprehensive)
cargo test --workspace --all-targets
nix flake check --accept-flake-config --no-build-output
```

### Development
```bash
# Enter development shell
dx run shell --pure
dx run shell -- cargo clippy -- -D warnings

# Router debugging
dx check router --explain cargo
dx check doctor shell-routing

# Build with git handling
dx build dx --wip --verbose       # Auto-stash + verbose
dx build dx --strict --release    # Production-ready
dx build dx --dry-run             # Preview only
```

### CI/Validation
```bash
# Local CI (full pipeline)
./scripts/dx-local-ci.sh

# Offline reproducibility
NIX_OFFLINE=1 nix flake check --accept-flake-config
dx check flake --offline --quiet

# SARIF output (where supported)
dx check host --json --sarif
dx check self --json --sarif
```

### Troubleshooting
```bash
# Environment diagnostics
dx path print
dx path doctor
dx devshell detect --json
dx devshell status --json

# Router status
dx check router --explain git
dx check router --explain cargo
dx check router --explain just
```

---

*This WARP.md is maintained alongside the codebase. All commands should be validated against the current implementation.*

<citations>
<document>
    <document_type>RULE</document_type>
    <document_id>1PmYgR22z7IhSF8iMKW3WX</document_id>
</document>
<document>
    <document_type>RULE</document_type>
    <document_id>HwadMsnqJGWFiOGalkd6VB</document_id>
</document>
<document>
    <document_type>RULE</document_type>
    <document_id>Bf8DD7u948XD72RNmBI1Ac</document_id>
</document>
<document>
    <document_type>RULE</document_type>
    <document_id>pgpxWWleA7ceAGHdEkxVA3</document_id>
</document>
<document>
    <document_type>RULE</document_type>
    <document_id>cD48ULDceMamFAYJ3JLR3i</document_id>
</document>
<document>
    <document_type>RULE</document_type>
    <document_id>bvm0ooRoB9Zjhn1ey1ZeVB</document_id>
</document>
</citations>