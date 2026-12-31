# DX Contract Invariant

**Version**: 1.0  
**Last Updated**: 2025-08-29  
**Status**: ✅ ENFORCED

## Core Invariant

> **DX core and Warp hooks must work with `PATH = ~/.dx/bin:/bin`, no external binaries permitted.**

This contract ensures deterministic behavior across all environments by eliminating dependency on system-provided tools outside of essential Unix utilities.

## Contract Enforcement

### PATH Restrictions
- **ALLOWED**: `~/.dx/bin:/bin` (only)
- **FORBIDDEN**: `/usr/bin`, `/usr/local/bin`, `/opt/*/bin`, system package manager paths
- **EXCEPTION**: Temporary PATH expansion inside devshells via `$DX_ALLOWED_PATHS`

### Tool Access Patterns
```bash
# ✅ CORRECT: Use builtin shell features
case "$OSTYPE" in
  darwin*) os="Darwin" ;;
  linux*)  os="Linux" ;;
esac

# ✅ CORRECT: Route through dx for external tools
dx run tool cargo build
dx run shell -- direnv allow

# ❌ FORBIDDEN: Direct external tool access
/usr/bin/uname -s
git rev-parse --is-inside-work-tree
```

### Integration Points

#### Warp Hooks
- Must use `$OSTYPE` instead of calling `/usr/bin/uname`
- Filesystem detection via shell builtins only
- No `sed`, `awk`, `grep` from system paths

#### DX CLI
- Platform detection at build-time via `DX_UNAME`
- Extension discovery through XDG paths only
- Builtin subcommands (`check`, `build`, `run`, `devshell`)

#### Git Integration
- Refuse devshell entry from a dirty tree and leave the work untouched; stash it only with `--wip`, and print the line that brings it back
- Flake tracking enforcement for Nix compatibility
- Clean working tree guarantees for reproducible builds

## Guarantees

### Reproducibility
```bash
# Any fresh clone produces identical dx binary
git clone <repo>
nix develop --command cargo build --release --bin dx
# → Deterministic binary with embedded platform info
```

### Isolation
```bash
# Global shell respects strict PATH
echo $PATH  # → ~/.dx/bin:/bin

# Devshells get controlled tool access  
dx run shell
echo $PATH  # → ~/.dx/bin:/bin:$DX_ALLOWED_PATHS
```

### Safety
```bash
# Missing tools trigger helpful routing hints
cargo build
# → dx: tool "cargo" not available
#    hint: dx run tool cargo build --refresh
```

## Implementation Status

| Component | Status | Invariant Compliance |
|-----------|---------|---------------------|
| `dx` CLI | ✅ COMPLIANT | Builtin subcommands, no external deps |
| Warp hooks | ✅ COMPLIANT | Shell builtins only, `$OSTYPE` detection |
| PATH guard | ✅ COMPLIANT | Ultra-strict enforcement active |
| Git integration | 🔄 IN PROGRESS | Auto-stash implementation pending |
| Devshell routing | ✅ COMPLIANT | Controlled tool access via `$DX_ALLOWED_PATHS` |

## Contract Validation

### Build Test
```bash
# Must succeed with clean PATH
export PATH=~/.dx/bin:/bin
cargo build --release --bin dx
dx check host --json
```

### Integration Test  
```bash
# Must work without system tools
dx devshell activate
dx run shell -- echo "SUCCESS"  
dx run tool cargo --version
```

### Warp Test
```bash
# Must emit DCS without external commands
# (Tested in interactive Warp terminal)
# → Should show enhanced terminal features without errors
```

## Future Extensions

All new DX functionality must:
1. **Honor the PATH contract** - No dependencies on `/usr/bin/*` tools
2. **Provide routing alternatives** - `dx run tool X` for external dependencies  
3. **Maintain determinism** - Build-time detection over runtime discovery
4. **Document compliance** - Update this invariant for new components

## Emergency Override

In exceptional circumstances, the contract can be temporarily bypassed:

```bash
# Expand PATH for specific operations only
export PATH="/usr/local/bin:/usr/bin:$PATH"
dx run shell  # ← Still maintains contract inside devshell
```

**CRITICAL**: Any override usage must be documented and have a migration plan back to contract compliance.

---

**Invariant Locked**: This design constraint is foundational to DX's deterministic behavior. Changes require full regression testing and documentation updates.
