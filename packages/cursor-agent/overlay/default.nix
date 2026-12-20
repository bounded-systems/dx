{ fenix }: final: prev: let
  frameworks = final.darwin.apple_sdk.frameworks;
  pkgs = final;
in {
  cursor-agent = final.callPackage ./.. {
    inherit fenix frameworks pkgs;
  };
}
