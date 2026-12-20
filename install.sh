#!/usr/bin/env bash
set -euo pipefail

# === dx Install - Build and Install dx Binary ===
# Purpose: Build dx via Nix flakes, install to ~/.dx/bin/dx
# Expectations: Requires nix to be available (run bootstrap.sh first)

FLAKE_PATH="${1:-$PWD}"
DXBIN="$HOME/.dx/bin"
DX_STATE="$HOME/.dx/nix"

echo "🔧 dx install - Building dx binary"
echo "   Flake path: $FLAKE_PATH"
echo "   Target: ~/.dx/bin/dx"

# === Verify Prerequisites ===
if [ ! -x "$DXBIN/nix" ]; then
    echo "❌ nix not found at ~/.dx/bin/nix" >&2
    echo "   Run ./bootstrap.sh first" >&2
    exit 1
fi

# === Set Minimal PATH ===
export PATH="$DXBIN:/bin:/sbin"

# === Configure Nix State ===
export NIX_CONF_DIR="$DX_STATE/etc"
mkdir -p "$NIX_CONF_DIR"

# === Determine User Configuration ===
USER="${USER:-$(whoami)}"
HM_CONFIG_ATTR="homeManagerConfigurations.$USER"

# === Build Home Manager Activation Package ===
echo "🏗️  Building Home Manager configuration..."
NIX_CONFIG="experimental-features = nix-command flakes" \
"$DXBIN/nix" build \
  --extra-experimental-features "nix-command flakes" \
  --no-link \
  --print-out-paths \
  "$FLAKE_PATH#$HM_CONFIG_ATTR.activationPackage" \
  > "$DX_STATE/activation-path.txt"

ACTIVATION_PATH="$(cat "$DX_STATE/activation-path.txt")"
echo "📦 Built activation package: $ACTIVATION_PATH"

# === Activate Home Manager Configuration ===
echo "⚙️  Activating Home Manager configuration..."
"$ACTIVATION_PATH/activate"

# === Validate dx Installation ===
echo "🔍 Validating dx installation..."

if [ ! -x "$DXBIN/dx" ]; then
    echo "❌ dx binary not found at ~/.dx/bin/dx" >&2
    exit 1
fi

if ! "$DXBIN/dx" --version >/dev/null 2>&1; then
    echo "❌ dx binary failed to run" >&2
    exit 1
fi

# === Success ===
DX_VERSION="$("$DXBIN/dx" --version | head -1)"
echo "✅ dx installation complete!"
echo "   $DX_VERSION"
echo "   Location: ~/.dx/bin/dx"
echo ""
echo "Next: Run ./setup.sh to configure environment hardening"
echo "      Or run: dx --version to verify manually"
