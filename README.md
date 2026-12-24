# Robert DeLanghe's Dotfiles

> **Integrated Development Control Loop for Rails, Rust, and AI** — fully deterministic, Nix-first with Home Manager + flakes

Everything possible is declarative and pinned via flake.lock. No external package managers required for CLI tooling. One command reproducibility across machines.

## 🚀 Quick Start

### Prerequisites
- **macOS** (Apple Silicon or Intel) or Linux, with flakes-enabled Nix already installed ([Determinate Systems installer](https://install.determinate.systems/nix) recommended, or whatever this machine already uses — nix-darwin, standalone Nix, etc.)
- **Note**: Homebrew is optional and not required for CLI tools or this setup

### Step 1 — get the `dx` binary (this is the whole install, for most people)

```bash
nix profile install "github:bounded-systems/dx#dx"

dx --version
```

That's it. This builds and installs just the `dx` binary via this machine's *existing* Nix — no separate Nix runtime, no Home Manager activation, no PATH changes, nothing else touched. If you already have a working Nix (nix-darwin, Determinate, standalone), this is the only step you need.

Prefer not to pollute your default profile? `nix build "github:bounded-systems/dx#dx"` and symlink `./result/bin/dx` onto your own PATH instead — same binary, your call on placement.

### Step 2 — optional: full environment hardening

Everything below is opt-in, not part of getting `dx` itself. It replaces `ZDOTDIR`, backs up and rewrites `.zshenv`, and hardens your shell's `PATH` down to `~/.dx/bin:/bin:/sbin` — a real, deliberate lockdown, not something to run by default on a machine you didn't build for it. See [`SETUP-GUIDE.md`](SETUP-GUIDE.md) for what each phase does before running any of this:

```bash
./bootstrap-minimal.sh   # installs a separate nix-portable to ~/.dx/bin/nix — only
                         # needed if you don't already have Nix; skip this if you do
./install.sh             # builds dx via Home Manager activation (heavier than Step 1
                         # above — pulls in the full home.nix, not just the binary)
./setup.sh               # PATH guard, ZDOTDIR takeover, strict PATH hardening
```

Run these only if you actually want the hardened, fully-managed shell environment this repo can provide — not as an assumed next step after Step 1.

### Daily Usage

```bash
# Single entrypoint for all development workflows
dx                    # Show all available commands
dx env:report        # Check environment status
dx setup             # Update environment

# Service management
dx gitea:up && dx docker:status  # Start local services

# Project development
cd ~/dev/repos/my-project
dx template:envrc .  # Add quiet .envrc template
dx env              # Enter nix develop shell
dx build web        # Docker buildx bake
```

## ❄️ Determinism and Reproducibility

**Core Philosophy**: All CLI dev tools, language toolchains, and development workflows are managed deterministically via Nix.

- **Declarative Configuration**: Home Manager modules and flake.nix define your entire environment
- **Pinned Dependencies**: flake.lock ensures identical tool versions across machines and time
- **Nix-first PATH**: Nix tools take precedence over system or external package manager binaries
- **Quiet Experience**: direnv and devshell configured for minimal noise, maximum focus
- **Environment Validation**: `dx env:report` confirms effective tool versions and paths
- **One-command Updates**: `dx setup` and `dx hm:update` maintain consistency

## 🛠️ What's Included (All Nix-managed)

### Core Development Toolchain
- **Git 2.44+** with comprehensive aliases and delta pager
- **Node.js 22** + pnpm for JavaScript/TypeScript projects
- **Rust 1.86+** via rustup with cargo-nextest, cargo-edit, sccache
- **Ruby 3.3** for Rails workflows
- **Docker CLI + Colima** (deterministic Docker Desktop alternative)
- **Essential CLI Tools**: jq, ripgrep, fd, fzf, bat, eza, tree, htop, curl, wget, gh

### Integrated Development Experience
- **`dx` CLI** - Single entrypoint for Rails/Rust/AI workflows
- **Starship prompt** - Fast, minimal with Git + Nix indicators
- **Quiet direnv + nix-direnv** - Silent environment activation for flake projects
- **Deterministic PATH** - Nix-managed tools first, predictable resolution
- **Project templates** - Ready-to-use quiet .envrc and PR validation templates

### Declarative Git Configuration
- **Identity**: Robert DeLanghe (version-controlled)
- **Smart aliases**: `g st`, `g lg`, `g cob`, etc.
- **Global ignores**: Nix artifacts, Cursor files, .rgitignore (aligns with user rules)
- **Modern defaults**: rebase, autosquash, zdiff3 conflicts, delta pager

## 🎯 dx CLI Commands

### Environment Management
```bash
dx setup                # Apply Home Manager config
dx env                  # Enter project devshell (nix develop)  
dx env:report          # Show development environment status
```

### Development Shell Integration
```bash
dx run shell            # Enter devshell (auto-warpifies in Warp terminal)
dx run shell --warpify  # Force Warp integration
dx run shell --         # Run commands in devshell
```

**Warp Terminal Integration**: When using Warp terminal, `dx run shell` automatically enables Warp integration for better shell experience. Use `DX_DISABLE_WARPIFY_AUTO=1` to opt out, or `DX_FORCE_WARPIFY=1` to force integration in any terminal.

### Service Orchestration
```bash
dx proxy:allow <host> [ttl]  # Allow host via emergency network
dx gitea:up             # Start local Gitea (no egress)
dx gitea:down           # Stop local Gitea
dx gitea:status         # Check Gitea status
dx gitea:logs           # View Gitea logs
```

### Docker Management
```bash
dx docker:status        # Show Docker status
dx docker:prune         # Clean up Docker resources
```

### Build & Deployment
```bash
dx build [target]       # Build via docker buildx bake
```

### Project Templates
```bash
dx template:envrc <dir>  # Add quiet .envrc for flake projects
dx template:pr <dir>     # Add PR template with scope validation
```

### Home Manager
```bash
dx hm:update            # Update flake + switch (one command)
```

## 🔧 Optional Homebrew (non-deterministic, GUI-only)

**Philosophy**: Everything CLI and language toolchains are Nix-managed for determinism. Homebrew may be used for GUI applications or macOS tools not available in nixpkgs.

- **PATH Priority**: Nix remains ahead of Homebrew; in development shells, Nix tools are authoritative
- **Non-reproducible**: Brewfile usage is optional and not part of the reproducible state of this repo
- **Transitional Helpers**: `dx` includes `brew:freeze` and `brew:apply` for migration, but they are not part of the core documented workflow

### Homebrew Commands (if needed)
```bash
dx brew:freeze         # Save current Brew state to ~/.Brewfile (non-deterministic)
dx brew:apply          # Install from ~/.Brewfile (non-deterministic)
```

**Note**: These are transitional helpers only. The deterministic environment relies entirely on Nix.

## 📁 Repository Structure

```
~/dev/dotfiles/
├── flake.nix                 # Home Manager flake configuration
├── home.nix                  # Main Home Manager configuration
├── flake.lock               # Locked dependencies for reproducibility
└── README.md               # This file

~/.config/dev-templates/     # Project templates (managed by HM)
├── .envrc                  # Quiet direnv + flakes template
└── PULL_REQUEST_TEMPLATE.md # PR template with scope validation

~/.local/bin/               # User scripts (managed by HM)
└── dx                     # Main DX CLI entrypoint
```

## 🔄 Updating

```bash
# Update Home Manager configuration
dx setup

# Update flake dependencies and switch
dx hm:update

# Or manually:
cd ~/dev/dotfiles
nix flake update
nix run github:nix-community/home-manager/release-24.05 -- switch --flake .#bobby
```

## 🌐 Integration with Existing Projects

This setup seamlessly integrates with existing Nix flake projects:

```bash
cd ~/dev/repos/peeker        # Your existing flake project
# direnv automatically activates (quietly!)
# Node 22 from project flake overrides global Node
```

### Quiet .envrc Template
```bash
dx template:envrc ~/dev/repos/my-new-project
cd ~/dev/repos/my-new-project
direnv allow
# Silent activation with project-specific dependencies
```

## 🎨 Customization

### Modify Tools
Edit `home.packages` in [`home.nix`](./home.nix) and run `dx setup`.

### Add dx Commands
Edit the `dx` script definition in [`home.nix`](./home.nix) under `home.file.".local/bin/dx"`.

### Git Configuration
Modify `programs.git` section in [`home.nix`](./home.nix).

### Shell Aliases
Add to `programs.zsh.shellAliases` in [`home.nix`](./home.nix).

## ✅ Validation

After installation or making changes, validate that everything is working:

### Quick Check
```bash
# Verify basic dx functionality
dx --version
dx help
dx env:report
```

### Comprehensive Validation
```bash
# Run complete validation suite
./dx-validate.sh    # Comprehensive dx CLI functionality test
./dx-test.sh        # Bootstrap and core system tests
```

### Manual Verification
```bash
# Check dx is in PATH and working
which dx
dx ext list

# Verify extensions are discovered
dx

# Check environment integration
echo $PATH | grep dx
```

## 🚨 Troubleshooting

### Tool Not Found
```bash
dx env:report  # Check what's installed where
./dx-validate.sh  # Run comprehensive validation
```

### Home Manager Issues
```bash
# Full rebuild
cd ~/dev/dotfiles
nix run github:nix-community/home-manager/release-24.05 -- switch --flake .#bobby
```

### PATH Problems
```bash
# Check PATH priority
echo $PATH | tr ':' '\n' | nl
# Validate dx PATH integration
./dx-validate.sh
```

## 🎯 Design Principles

1. **Deterministic and Reproducible**: flake.lock pinning ensures identical outputs across machines and time
2. **Nix-first**: All CLI tooling and language toolchains via nixpkgs and Home Manager
3. **Declarative**: Version-controlled configuration of tools, shell, Git, and templates
4. **Quiet**: direnv/devshell configured for minimal noise, maximum focus
5. **Integrated**: Single `dx` entrypoint for Rails, Rust, and AI workflows
6. **Secure and Minimal**: Avoid non-deterministic sources for core workflows
7. **Evolvable**: Optional Homebrew appendix for GUI-only needs; not part of core

**User Preferences Aligned**:
- Cursor and rgitignore files are globally ignored
- Preference for Rust-based automation and gh extensions
- Quiet shell and development environment experience

---

**Ready to use on any machine!** 🎉

*For issues or enhancements, create an issue or PR on this repository.*
