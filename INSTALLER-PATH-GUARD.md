# dx Bootstrap with Integrated PATH Guard System

This document describes how the `bootstrap.sh` installer sets up a complete, deterministic PATH guard system alongside the dx development environment.

## Overview

The bootstrap installer now includes a comprehensive PATH hardening system that:

1. **Installs dx binary** to `~/.dx/bin/dx` via Home Manager
2. **Sets up PATH guard system** with strict `~/.dx/bin:/bin:/sbin` enforcement
3. **Creates managed ZDOTDIR** at `~/.dx/zdotdir` for all zsh configuration
4. **Installs system-level snitch** in `/etc/zshenv` for forensic PATH tracking
5. **Provides NDJSON logging** of all PATH mutations and enforcement events

## What Gets Installed

### Core Directory Structure
```
~/.dx/
├── bin/                     # Strict PATH directory with dx + system commands
│   ├── dx                   # Main dx binary (from Home Manager)
│   ├── nix -> cache/nix-portable-*  # Symlink to nix-portable
│   └── {find,head,tail,...} # Essential system command symlinks
├── lib/
│   └── dx-path-guard.zsh    # Pure-zsh PATH enforcement library
├── logs/
│   └── zsh-path.ndjson      # PATH event logs (NDJSON format)
├── zdotdir/                 # Managed ZDOTDIR for all zsh files
│   ├── .zshenv              # Early PATH enforcement
│   ├── .zprofile           # Login shell PATH enforcement  
│   ├── .zshrc              # Interactive shell PATH enforcement
│   ├── .zlogin             # Minimal login completion
│   └── .zlogout            # Minimal logout tasks
├── forensics/              # Shell startup traces and diagnostics
├── cache/                  # nix-portable downloads
└── nix/                    # Isolated Nix state for bootstrap
```

### System Files
- **`~/.zshenv`**: Bootstrap file that sets `ZDOTDIR` and enforces initial PATH
- **`/etc/zshenv.dx-snitch`**: System-level PATH logger (installed with sudo if available)
- **`/etc/zshenv`**: Modified to include the snitch (with backup created)

## PATH Enforcement Policy

### Strict PATH Policy
- **Allowed PATH**: `$HOME/.dx/bin:/bin:/sbin` (and nothing else)
- **Enforcement Points**: User `.zshenv`, ZDOTDIR `.zshenv`, `.zprofile`, `.zshrc`
- **Detection & Correction**: Automatic with NDJSON logging
- **System Integration**: Early detection via `/etc/zshenv` snitch

### Essential System Commands
The installer automatically symlinks essential system commands to `~/.dx/bin`:
```bash
find head tail env awk base64 basename cat curl cut dirname 
grep install mktemp od readlink shasum sort tr uname uniq whoami
```

## Installation Process

### 1. Standard dx Installation
- Downloads and verifies nix-portable with pinned SHA256
- Builds Home Manager configuration via Nix flakes
- Activates Home Manager to install dx binary

### 2. PATH Guard System Setup
- Creates `~/.dx/{lib,logs,zdotdir,forensics}` directories
- Installs essential system command symlinks
- Creates pure-zsh PATH guard library
- Sets up managed ZDOTDIR configuration files
- Backs up existing `~/.zshenv` (timestamped)
- Creates bootstrap `~/.zshenv` with ZDOTDIR and PATH enforcement

### 3. System-Level Integration (Optional)
- Installs PATH snitch to `/etc/zshenv.dx-snitch` (requires sudo)
- Modifies `/etc/zshenv` to include snitch (with backup)
- Provides early PATH snapshots for forensic analysis

### 4. Validation
- Tests dx binary installation and functionality
- Verifies PATH guard library installation
- Confirms ZDOTDIR bootstrap configuration
- Reports complete system status

## Features

### 🔒 Path Hardening
- **Deterministic**: Same PATH across all shell types and invocations
- **Enforced**: Automatic correction of PATH mutations
- **Logged**: Complete audit trail in NDJSON format
- **Forensic**: System-level early PATH snapshots

### 📊 Monitoring & Logging
- **NDJSON Format**: Machine-readable event logging
- **Event Types**: `enter`, `mismatch`, `enforce`, `ok`
- **Metadata**: Process IDs, shell level, interactive flags, timestamps
- **Stages**: `/etc/zshenv`, `user.zshenv`, `zdotdir.zshenv`, `zdotdir.zprofile`, `zdotdir.zshrc`

### 🏠 Managed ZDOTDIR
- **Centralized**: All zsh configuration under `~/.dx/zdotdir`
- **Versioned**: Managed files with consistent headers
- **Minimal**: Quiet, focused configuration
- **Extensible**: Easy to add custom configuration

### 🔄 Idempotent & Safe
- **Backup System**: Automatic timestamped backups of existing files
- **Detection**: Checks for existing installations
- **Non-destructive**: Won't overwrite existing dx installations
- **Rollback**: Clear path to restore from backups

## Usage After Installation

### Verification Commands
```bash
# Check installation
dx --version
echo $ZDOTDIR                    # Should show ~/.dx/zdotdir  
echo $PATH                       # Should be ~/.dx/bin:/bin:/sbin
test "$PATH" = "$HOME/.dx/bin:/bin:/sbin" && echo "PATH OK"

# Check PATH guard system
tail ~/.dx/logs/zsh-path.ndjson  # View recent PATH events
ls -la ~/.dx/zdotdir/            # View managed files
```

### Shell Testing
```bash
# Test different shell types
zsh -lc 'echo "login: $PATH"'          # Login shell
zsh -ic 'echo "interactive: $PATH"'    # Interactive shell  
zsh -c  'echo "non-interactive: $PATH"' # Non-interactive shell

# Test PATH tampering detection
zsh -ic 'export PATH="/usr/bin:$PATH"; echo "tampered: $PATH"; source ~/.dx/zdotdir/.zshrc; echo "corrected: $PATH"'
```

### Environment Variables
```bash
# Control PATH guard behavior
export DX_PATH_ENFORCE=0                # Disable enforcement (log only)
export DX_PATH_STRICT_TTY_WARN=1       # Enable TTY warnings
export DX_PATH_TRACE=1                 # Enable verbose logging
export DX_PATH_SNITCH_DISABLED=1       # Disable system snitch
```

## Integration with Home Manager

The PATH guard system works alongside Home Manager configurations:

### Home Manager Focus
- Manages package installations and basic environment setup
- Sets initial PATH with `lib.mkForce` for fallback
- Handles VS Code, Git, direnv, and other program configurations

### PATH Guard Focus  
- Runtime PATH enforcement and mutation detection
- Shell startup configuration management via ZDOTDIR
- Forensic logging and audit trail
- Essential system command availability

### Complementary Design
- Home Manager provides the foundation
- PATH guard provides runtime enforcement
- Both work together for deterministic shell environment

## Troubleshooting

### Common Issues

**Bootstrap fails with "command not found"**:
- The installer adds missing system commands automatically
- Check that `/usr/bin` contains the required commands

**PATH not enforced after installation**:
- Restart shell completely: `exec zsh`
- Check that `~/.zshenv` contains ZDOTDIR bootstrap
- Verify PATH guard library exists: `ls ~/.dx/lib/dx-path-guard.zsh`

**System snitch not installed**:
- Requires sudo access for `/etc/zshenv` modification
- Can be installed manually later with sudo
- System still works without snitch (user-level enforcement remains)

### Rollback Procedure
```bash
# Restore previous .zshenv (find latest backup)
ls ~/.zshenv.dx.bak.*
cp ~/.zshenv.dx.bak.TIMESTAMP ~/.zshenv

# Remove PATH guard system
rm -rf ~/.dx/zdotdir ~/.dx/lib/dx-path-guard.zsh

# Optional: Remove system snitch
sudo rm /etc/zshenv.dx-snitch
# Restore /etc/zshenv from backup if needed
```

### Manual Installation
If automatic system snitch installation failed:
```bash
# Install system snitch manually
sudo cp ~/.dx/README-path-guard.md /tmp/  # Copy reference
# Follow manual snitch installation steps from README
```

## Security Considerations

### Minimal Attack Surface
- Pure-zsh implementation (no external dependencies)
- Only modifies user files and optionally `/etc/zshenv`
- System commands accessed via verified symlinks
- No privileged operations beyond optional system snitch

### Audit Trail
- Complete NDJSON log of PATH events
- Timestamped with process metadata
- Forensic snapshots from system-level snitch
- Easy to parse and analyze programmatically

### Fail-Safe Design
- System works even if PATH guard components fail
- Graceful degradation with warnings
- Non-blocking enforcement (continues shell startup)
- Clear rollback procedures

---

This integrated system provides a robust, deterministic shell environment with complete PATH control, comprehensive logging, and seamless integration with existing dx workflows.
