{
  description = "Development shell";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils, ... }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = nixpkgs.legacyPackages.${system};
      in
      {
        devShells = {
          # Default development shell (with system access)
          default = pkgs.mkShell {
            packages = with pkgs; [
              # Core development tools
              git
              curl
              wget
              
              # Add your project dependencies here
              # Example: nodejs, python3, rustc, go, etc.
            ];

            shellHook = ''
              echo "📦 Entering development shell (default mode)"
              echo "Available packages: git, curl, wget + system packages"
              echo ""
              echo "Customize this shell by editing flake.nix"
            '';

            # Allow access to system packages
            NIX_SHELL_NAME = "dx-default";
          };

          # Pure shell available as alternative
          pure = pkgs.mkShell {
            packages = with pkgs; [
              git
              curl
              wget
            ];

            shellHook = ''
              echo "🔒 Entering pure development shell"
              echo "Available packages: git, curl, wget (isolated)"
              echo ""
              echo "Switch back to default: direnv reload && use flake .#default"
            '';

            NIX_SHELL_NAME = "dx-pure";
          };
        };
      });
}
