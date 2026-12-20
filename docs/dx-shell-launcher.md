# DX Shell Launcher Implementation Guide

This document defines the implementation requirements for `dx run shell` to ensure proper lock file handling and PATH policy enforcement.

## Core Requirements

### 1. Lock File Safety
Controlling when and how the `flake.lock` file is modified is critical for deterministic development environments.

#### Lock File Write Prevention
**NEVER** mutate `flake.lock` during shell activation:

```bash
# ✅ CORRECT - dx run shell implementation
nix develop --no-write-lock-file --pure .#default

# ✅ CORRECT - dx run shell --impure implementation  
nix develop --no-write-lock-file .#default

# ❌ WRONG - causes lock mutations
nix develop .#default
```

### 2. Lock File Management
Lock updates are **explicit only** and controlled by two flags:

- `--commit-lock-file`: Allow writing and committing lock file changes
- `--refresh`: Force refresh of lock file (implies allow writes)

```bash
# Update lock file (explicit command)
dx run tool nix flake lock --commit-lock-file

# Update inputs and lock (explicit command)
dx run tool nix flake lock --commit-lock-file --refresh

# Prevent lock file writes (default)
dx run tool nix flake lock
```

### 3. PATH Guard Enforcement
Before spawning shell, rebuild symlink farm atomically:

```bash
# 1. Build new symlink farm in temp location
# 2. Atomic swap into ~/.dx/bin  
# 3. Launch shell with: PATH="$HOME/.dx/bin:/bin"
```

## Shell Command Matrix

| Command | Nix Args | Purpose |
|---------|----------|---------|
| `dx run shell` | `--no-write-lock-file --pure .#default` | Pure devshell (recommended) |
| `dx run shell --impure` | `--no-write-lock-file .#default` | Impure devshell (when needed) |
| `dx run shell --bootstrap` | `--no-write-lock-file --pure ~/.dx/bootstrap` | Emergency shell |

## Bootstrap Shell Specification

Location: `~/.dx/bootstrap/flake.nix`

```nix
{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  
  outputs = { nixpkgs, ... }: {
    devShells.default = nixpkgs.legacyPackages.${builtins.currentSystem}.mkShell {
      name = "dx-bootstrap";
      packages = with nixpkgs.legacyPackages.${builtins.currentSystem}; [
        # POSIX essentials
        coreutils gnused findutils diffutils
        # VCS and environment
        git direnv
        # Nix tools
        nixVersions.stable
        # GitHub (if commonly used)
        gh
      ];
      shellHook = ''
        export DIRENV_LOG_FORMAT=""
        export DX_DEV_SHELL_ACTIVE=1
        export DX_DEV_SHELL_MODE="bootstrap"
        export PATH="$HOME/.dx/bin:/bin"
        echo "🛠️ DX Bootstrap shell active"
      '';
    };
  };
}
```

## Error Handling & Hints

### Flake Not Tracked
```
dx: flake.nix is not tracked by git
hint: fix → git add flake.nix && git commit -m "track flake"
      then → dx run tool nix --refresh flake lock
      or   → dx run shell --bootstrap
```

### Lock File Conflicts
```
dx: flake.lock has uncommitted changes
hint: review → git diff flake.lock
      commit → git add flake.lock && git commit -m "update flake.lock"
      or reset → git checkout -- flake.lock
```

### Missing DevShell
```
dx: devShell not defined in flake
hint: add → devShells.default to flake.nix
      or  → dx run shell --bootstrap
```

## Implementation Checklist

### Shell Activation
- [ ] Always use `--no-write-lock-file`
- [ ] Support both `--pure` (default) and `--impure` modes  
- [ ] Rebuild `~/.dx/bin` symlink farm before shell launch
- [ ] Set `PATH="$HOME/.dx/bin:/bin"` 
- [ ] Never suggest `nix develop` in error messages

### Lock File Management
- [ ] Explicit lock resolution: `dx run tool nix --refresh flake lock`
- [ ] Lock updates: `dx run tool nix --refresh flake update`
- [ ] Verify flake.lock is tracked before shell activation
- [ ] Provide helpful hints for lock file issues

### Bootstrap Safety
- [ ] Maintain `~/.dx/bootstrap/flake.nix` with essentials
- [ ] Support `dx run shell --bootstrap` for emergencies
- [ ] Bootstrap shell includes: POSIX utils, git, direnv, nix
- [ ] Same PATH policy applies to bootstrap shell

## Testing Commands

```bash
# Verify lock file is stable
git ls-files --error-unmatch flake.lock
dx run tool nix --refresh flake lock

# Test shell activation doesn't write lock
dx run shell -- echo OK

# Verify full environment
dx run shell -- command -v uname sed find xargs diff direnv git

# Test GitHub integration (if applicable)
git remote -v | grep -qi github && dx run shell -- command -v gh || true

# Verify PATH policy
dx run shell -- env | grep '^PATH='  # expect ~/.dx/bin:/bin
```
