# DX Provider Mapping Reference

This document defines the canonical mapping between command-line tools and their Nix package providers for the dx router system.

## Core POSIX Utilities

```
uname     → coreutils
sed       → gnused  
find      → findutils
xargs     → findutils
diff      → diffutils
```

## Development Tools

```
git       → git
gh        → gh
jq        → jq
curl      → curl
wget      → wget
tree      → tree
bat       → bat
fd        → fd
ripgrep   → ripgrep
direnv    → direnv
```

## Build Tools

```
just      → just
cargo     → rustc  # Note: rustc package provides cargo
rustc     → rustc
gcc       → gcc
make      → gnumake
pkg-config → pkg-config
```

## Implementation Notes

1. **For dx __provider-for**: Return the package name for the given command
2. **For dx __router-suggest**: Use this mapping to provide install hints
3. **Fallback behavior**: If no provider is known, suggest `dx run tool <cmd> --refresh`
4. **Install workflow**: `dx devshell add <provider>` should add the package to flake.nix buildInputs

## Example dx Router Outputs

### Tool missing outside devshell:
```
dx: tool "cursor" is not available on PATH (policy: ~/.dx/bin:/bin)
hint: use → dx run tool cursor --refresh
      or  → dx run shell
```

### Tool missing inside devshell with known provider:
```
dx: tool "sed" is not available in this devshell
hint: provider → gnused
install: dx devshell add gnused  # then: direnv reload
```

### Tool missing inside devshell with unknown provider:
```
dx: tool "unknown-cmd" is not available in this devshell
hint: use → dx run tool unknown-cmd --refresh
      or  → add to flake.nix buildInputs manually
```
