# DX Bootstrap Flake Template
# Location: ~/.dx/bootstrap/flake.nix
# Purpose: Emergency shell with POSIX essentials when project flake unavailable

{
  description = "DX Bootstrap Shell - Emergency development environment";
  
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };
  
  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f {
        pkgs = nixpkgs.legacyPackages.${system};
        inherit system;
      });
    in
    {
      devShells = forAllSystems ({ pkgs, system }: {
        default = pkgs.mkShell {
          name = "dx-bootstrap";
          
          packages = with pkgs; [
            # POSIX essentials (documented provider mapping)
            coreutils    # uname, etc.
            gnused       # sed
            findutils    # find, xargs
            diffutils    # diff
            
            # VCS and environment management
            git
            direnv
            
            # Nix tools for flake management
            nixVersions.stable
            
            # GitHub CLI (commonly needed)
            gh
            
            # Basic development tools
            curl
            wget
            jq
            tree
          ];
          
          shellHook = ''
            # Quiet direnv
            export DIRENV_LOG_FORMAT=""
            
            # DX devshell contract
            export DX_DEV_SHELL_ACTIVE=1
            export DX_DEV_SHELL_MODE="bootstrap"
            export DX_DEV_SHELL_SOURCE="bootstrap"
            
            # PATH enforcement (same policy as project shells)
            export PATH="$HOME/.dx/bin:/bin"
            
            # Warp safety (prevent TTY conflicts)
            export WARP_BOOTSTRAPPED=1
            export WARP_HONOR_PS1=1
            alias stty='command stty'
            
            echo "🛠️  DX Bootstrap shell active"
            echo "📦 Emergency environment with POSIX essentials"
            echo "💡 Use 'dx run tool nix --refresh flake lock' to setup project"
            echo "🔄 Then 'dx run shell' to enter project devshell"
          '';
        };
      });
      
      # Make the bootstrap flake self-contained
      packages = forAllSystems ({ pkgs, system }: {
        default = pkgs.writeShellScriptBin "dx-bootstrap-setup" ''
          set -euo pipefail
          
          bootstrap_dir="$HOME/.dx/bootstrap"
          mkdir -p "$bootstrap_dir"
          
          if [ ! -f "$bootstrap_dir/flake.nix" ]; then
            echo "Setting up DX bootstrap flake..."
            cp "${self}/templates/bootstrap-flake.nix" "$bootstrap_dir/flake.nix"
            cd "$bootstrap_dir"
            nix flake lock
            echo "✅ Bootstrap flake ready at $bootstrap_dir"
          else
            echo "✅ Bootstrap flake already exists at $bootstrap_dir"
          fi
        '';
      });
    };
}
