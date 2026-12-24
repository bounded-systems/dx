# dx Setup Guide

## Just want the `dx` binary?

```bash
nix profile install "github:bounded-systems/dx#dx"
```

That's the whole thing, if you already have a working flakes-enabled Nix (which this repo assumes — nix-darwin, Determinate, standalone, whatever). No separate Nix runtime, no Home Manager activation, no PATH or shell changes. Stop reading here unless you specifically want the rest.

## The optional three-phase hardening path

Everything below is a **separate, opt-in** environment-hardening flow — not additional steps implied after getting the binary above. It's for a machine you deliberately want `dx` to fully manage (PATH, `ZDOTDIR`, shell init), typically a fresh machine with no Nix yet at all. Each phase has a single, focused responsibility and can be run independently:

1. **Bootstrap** (`bootstrap-minimal.sh`) — installs a *separate*, self-contained `nix-portable` to `~/.dx/bin/nix`. Only relevant if you don't already have Nix; redundant (and needlessly heavier) if you do — use the one-liner above instead.
2. **Install** (`install.sh`) — builds `dx` via a full Home Manager activation through that nix-portable. Heavier than the one-liner: this pulls in this repo's entire `home.nix`, not just the `dx` binary.
3. **Setup** (`setup.sh`) — locks down the environment: PATH guard, managed `ZDOTDIR`, PATH hardened to `~/.dx/bin:/bin:/sbin`. A real, deliberate lockdown — read what it does below before running it.

### One-liner Installation (full hardening path)
```bash
# Complete three-phase setup
curl -fsSL <repo-url>/dx-setup | bash

# Or clone and run locally
git clone <repo-url> && cd dotfiles
./dx-setup
```

### Manual Phase-by-Phase
```bash
# Phase 1: Get Nix
./bootstrap-minimal.sh

# Phase 2: Get dx  
./install.sh

# Phase 3: Lock environment
./setup.sh
```

## Scripts Explained

### 🚀 `bootstrap-minimal.sh` - Get Nix

**Purpose**: Fetch and install nix-portable with minimal dependencies

**What it does**:
- Downloads pinned nix-portable with SHA256 verification
- Installs to `~/.dx/bin/nix`
- Creates minimal directory structure
- Sets temporary PATH for next phase
- Validates nix is working

**Dependencies**: `curl`, `bash`, `shasum`/`sha256sum`

**Idempotent**: Yes - won't re-download if nix-portable already exists

**Example**:
```bash
$ ./bootstrap-minimal.sh
🚀 dx bootstrap - Minimal Nix setup
   Architecture: aarch64
   Target: ~/.dx/bin/nix
📥 Downloading nix-portable...
✅ Downloaded and verified nix-portable
✅ Bootstrap complete - Nix available at ~/.dx/bin/nix

Next: Run ./install.sh to install dx binary
```

### 🔧 `install.sh` - Get dx Binary

**Purpose**: Build and install dx binary via Nix flakes

**What it does**:
- Validates nix is available from bootstrap phase
- Uses nix-portable to build Home Manager configuration
- Activates Home Manager to install dx binary
- Validates dx installation and functionality

**Dependencies**: `~/.dx/bin/nix` (from bootstrap phase)

**Idempotent**: Yes - Home Manager handles existing installations

**Example**:
```bash
$ ./install.sh
🔧 dx install - Building dx binary
   Flake path: /Users/bobby/dev/dotfiles
   Target: ~/.dx/bin/dx
🏗️  Building Home Manager configuration...
⚙️  Activating Home Manager configuration...
✅ dx installation complete!
   dx 0.1.0

Next: Run ./setup.sh to configure environment hardening
```

### 🔒 `setup.sh` - Lock Environment  

**Purpose**: Configure PATH guard system and environment hardening

**What it does**:
- Validates dx binary is available
- Installs PATH guard library (`dx-path-guard.zsh`)
- Creates managed ZDOTDIR (`~/.dx/zdotdir/`)
- Sets up essential system command symlinks
- Configures user bootstrap (`.zshenv`)
- Optionally installs system-level PATH snitch
- Validates complete setup

**Dependencies**: `~/.dx/bin/dx` (from install phase)

**Idempotent**: Yes - backs up existing files, won't overwrite

**Example**:
```bash
$ ./setup.sh
🔒 dx setup - Environment hardening
   Configuring PATH guard system
   Setting up managed ZDOTDIR
📚 Installing PATH guard system...
📦 Installing essential system commands...
🏠 Setting up managed ZDOTDIR...
🚀 Configuring user shell bootstrap...
💾 Backing up existing .zshenv...
✅ Environment hardening complete!

🔒 PATH hardened to: ~/.dx/bin:/bin:/sbin
📁 ZDOTDIR managed at: ~/.dx/zdotdir
📊 PATH logging: ~/.dx/logs/zsh-path.ndjson
```

### 🎯 `dx-setup` - Master Orchestrator

**Purpose**: Run all three phases in sequence with clear progress

**What it does**:
- Orchestrates the complete three-phase flow
- Provides clear phase separation and progress reporting
- Handles script discovery (prefers minimal versions)
- Shows comprehensive final status
- Provides verification commands

**Dependencies**: All three component scripts

## Installation Scenarios

### New Machine Setup
```bash
# Complete setup from scratch
curl -fsSL <repo-url>/dx-setup | bash
exec zsh  # Start hardened shell
dx --version  # Verify everything works
```

### Development/Testing
```bash
# Run phases individually for testing
./bootstrap-minimal.sh  # Just get Nix
./install.sh           # Just get dx
./setup.sh             # Just harden environment
```

### Existing Installation Updates
```bash
# Update dx binary only
./install.sh

# Reconfigure environment hardening
./setup.sh
```

### Troubleshooting Specific Phases
```bash
# Debug Nix issues
./bootstrap-minimal.sh

# Debug Home Manager/dx build issues  
./install.sh

# Debug PATH guard configuration
./setup.sh
```

## Environment Variables

### Bootstrap Phase
- `NP_VERSION` - nix-portable version (default: `v012`)
- `NP_SHA256_*` - Checksums for verification

### Install Phase  
- `FLAKE_PATH` - Path to flake configuration (default: `$PWD`)
- `USER` - Username for Home Manager config (default: `$(whoami)`)

### Setup Phase
- `DX_PATH_ENFORCE` - Enable PATH enforcement (default: `1`)
- `DX_PATH_STRICT_TTY_WARN` - TTY warnings (default: `0`)
- `DX_PATH_SNITCH_DISABLED` - Disable system snitch (default: unset)

## File Structure After Setup

```
~/.dx/
├── bin/                          # Strict PATH directory
│   ├── dx                        # Main dx binary (from install.sh)
│   ├── nix -> ../cache/nix-*     # Nix (from bootstrap-minimal.sh)
│   └── {find,head,tail,...}      # Essential commands (from setup.sh)
├── lib/
│   └── dx-path-guard.zsh         # PATH enforcement library (setup.sh)
├── logs/
│   └── zsh-path.ndjson          # PATH audit trail (setup.sh)
├── zdotdir/                     # Managed zsh config (setup.sh)
│   ├── .zshenv, .zprofile, .zshrc, .zlogin, .zlogout
│   └── # All managed by PATH guard system
├── cache/                       # Downloads (bootstrap-minimal.sh)
└── nix/                         # Isolated Nix state (install.sh)
```

## Validation Commands

After complete setup:
```bash
# Verify PATH enforcement
echo $PATH  # Should be: /Users/you/.dx/bin:/bin:/sbin
test "$PATH" = "$HOME/.dx/bin:/bin:/sbin" && echo "✅ PATH OK"

# Verify dx functionality
dx --version
command -v dx  # Should be ~/.dx/bin/dx

# Verify PATH guard system
ls -la ~/.dx/lib/dx-path-guard.zsh    # Should exist
echo $ZDOTDIR  # Should be ~/.dx/zdotdir
tail ~/.dx/logs/zsh-path.ndjson       # Should show PATH events

# Test shell types
zsh -lc 'echo "login: $PATH"'         # All should show strict PATH
zsh -ic 'echo "interactive: $PATH"'
zsh -c  'echo "non-interactive: $PATH"'
```

## Troubleshooting

### Bootstrap Phase Issues
- **"curl not found"**: Use system curl: `/usr/bin/curl`
- **"Checksum mismatch"**: Check network/proxy issues, verify NP_SHA256 values
- **"nix failed to start"**: Check disk space, file permissions

### Install Phase Issues  
- **"nix not found"**: Run bootstrap phase first
- **"Build failed"**: Check flake configuration, network connectivity
- **"dx not found after install"**: Check Home Manager activation logs

### Setup Phase Issues
- **"dx not found"**: Run install phase first
- **"PATH not enforced"**: Restart shell (`exec zsh`), check `.zshenv`
- **"System snitch failed"**: Requires sudo, can be skipped safely

### General Issues
```bash
# Check current phase completion
[ -x ~/.dx/bin/nix ] && echo "✅ Bootstrap complete"
[ -x ~/.dx/bin/dx ] && echo "✅ Install complete"  
[ -f ~/.dx/lib/dx-path-guard.zsh ] && echo "✅ Setup complete"

# Reset to clean state (nuclear option)
rm -rf ~/.dx
# Re-run setup phases
```

## Migration from Legacy bootstrap.sh

If you have the old monolithic `bootstrap.sh`:

1. **Backup current state**: Your existing installation keeps working
2. **Run new setup**: `./dx-setup` creates the new structure
3. **Compare**: Both old and new approaches create the same end result
4. **Switch**: The new approach is more maintainable and debuggable

The new scripts produce identical results to the legacy bootstrap but with better separation of concerns.

## Design Principles

### Single Responsibility
- **bootstrap-minimal.sh**: Only gets Nix working
- **install.sh**: Only builds and installs dx
- **setup.sh**: Only configures environment

### Unix Conventions
- **bootstrap**: First-run, minimal dependencies, idempotent
- **install**: Put software in place, handle upgrades  
- **setup**: Configure environment, integrate with system

### Safety & Reliability
- Each script validates prerequisites
- Idempotent operations (safe to re-run)
- Clear error messages and rollback paths
- Comprehensive validation at each phase

### Deterministic Results
- Pinned dependencies with checksums
- Reproducible across machines and time
- Complete audit trail via PATH guard system
- Declarative configuration via Nix/Home Manager

---

This three-phase approach provides better debuggability, clearer responsibilities, and follows Unix tool conventions while maintaining the same deterministic, secure end result.
