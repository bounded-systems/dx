# Nix configuration for trusted users and permissions
{ config, lib, pkgs, ... }:

{
  nix = {
    settings = {
      trusted-users = [ "root" "bobby" ];
      keep-outputs = true;
      keep-derivations = true;
      experimental-features = [ "nix-command" "flakes" ];
    };
  };
}
