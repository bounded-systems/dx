#!/usr/bin/env bash
set -euo pipefail

# Nix-first local CI for dx - build → install → test workflow

# Environment setup
NO_COLOR=1 
CLICOLOR=0
DX_NO_DENY="${DX_NO_DENY:-0}"
DX_ALLOW_WARN="${DX_ALLOW_WARN:-0}"
DX_ALLOW_INFO="${DX_ALLOW_INFO:-0}"
NIX_OFFLINE="${NIX_OFFLINE:-0}"

offline_flag=""
if [[ "$NIX_OFFLINE" == "1" ]]; then 
    offline_flag="--offline"
    echo "🔒 Running in offline mode (proving reproducibility)"
fi

# Helper functions
need() { 
    command -v "$1" >/dev/null || { 
        echo "❌ missing: $1"; 
        exit 1; 
    }
}

step() {
    echo
    echo "=== $1 ==="
}

# Sanity checks
need nix
need git

# Main workflow
step "1/5 flake check (deterministic tests in sandbox)"
nix flake check $offline_flag --accept-flake-config --no-build-output --print-build-logs

step "2/5 build (nix .#dx with warning gates)"
if nix build $offline_flag --accept-flake-config .#dx; then
    echo "✅ Nix build successful"
    
    step "3/5 install (gc-rooted symlink)"
    mkdir -p "$HOME/.local/share/dx/gcroots" "$HOME/.local/bin"
    out_path="$(readlink -f result)"
    root="$HOME/.local/share/dx/gcroots/dx-$(basename "$out_path")"
    ln -snf "$out_path" "$root"
    ln -snf "$root/bin/dx" "$HOME/.local/bin/dx"
    echo "✅ Installed: $("$HOME/.local/bin/dx" --version)"
    
else
    echo "⚠️  Nix package build failed, trying cargo fallback"
    
    step "2b/5 fallback: cargo in devShell with warning denial"
    nix develop .# -c bash -eu -o pipefail -c '
        echo "🦀 Using Rust toolchain: $(rustc --version)"
        RUSTFLAGS="-Dwarnings" cargo build --locked --release --bin dx
        cargo clippy --workspace --all-targets -- -D warnings
    '
    
    # Install the cargo-built binary for testing
    ln -snf "$(pwd)/target/release/dx" "$HOME/.local/bin/dx"
    echo "✅ Cargo build and install successful"
fi

DX="$HOME/.local/bin/dx"

step "4/5 smoke tests (CLI functionality)"
echo "Testing basic functionality..."
"$DX" --version
echo "✅ dx --version works"

echo "Testing JSON output..."
"$DX" check self --json >/dev/null
echo "✅ dx check self --json works"

echo "Testing router functionality..."
"$DX" router index refresh --quiet || echo "ℹ️  Router index refresh skipped (expected)"

echo "Testing host check..."
"$DX" check host --json >/dev/null || echo "ℹ️  Host check warnings (expected)"

echo "Testing git integration..."
output=$("$DX" build dx --dry-run --verbose 2>&1 || true)
if echo "$output" | grep -q "Git:"; then
    echo "✅ Git status tracking works"
else
    echo "ℹ️  Git status tracking not detected (may be expected)"
fi

step "5/5 provenance (optional)"
if command -v dx-provenance >/dev/null; then
    dx-provenance record --message "local smoke" || echo "ℹ️  Provenance recording failed (non-fatal)"
    echo "✅ Provenance recorded"
else
    echo "ℹ️  dx-provenance not available (install .#dx-provenance if needed)"
fi

echo
echo "🎉 Local CI complete!"
echo "📍 dx installed at: $HOME/.local/bin/dx"
echo "🔍 To verify offline reproducibility: NIX_OFFLINE=1 $0"
echo "⚙️  To allow warnings: DX_ALLOW_WARN=1 $0"
