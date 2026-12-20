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
          # Pure development shell (isolated environment)
          pure = pkgs.mkShell {
            packages = with pkgs; [
              # Core development tools
              git
              curl
              wget
              
              # Add your project dependencies here
              # Example: nodejs, python3, rustc, go, etc.
            ];

            shellHook = ''
              echo "🔒 Entering pure development shell"
              echo "Available packages: git, curl, wget"
              echo ""
              echo "Customize this shell by editing flake.nix"
            '';

            # Pure mode - no system packages
            NIX_SHELL_NAME = "dx-pure";
          };

          # Default to pure shell
          default = self.outputs.devShells.${system}.pure;
        };
      });
}
