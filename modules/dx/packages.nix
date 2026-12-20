{ config, lib, pkgs, ... }:

{
  config = {
    # Tool packages managed by Home Manager
    home.packages = with pkgs; [
      # Essential development tools
      # cursor-agent  # AI-assisted coding agent (commented out - not available)
    ];
    
    # Install home-manager CLI to user packages
    programs.home-manager.enable = true;

    # Install dx tools to ~/.dx/bin with proper shims
    # home.file.".dx/bin/cursor-agent" = {
    #   source = "${pkgs.cursor-agent}/bin/cursor-agent";
    #   executable = true;
    # };
  };
}
