{ fenix }: final: _prev: let
  inherit (final.darwin.apple_sdk) frameworks;
  pkgs = final;
in {
  cursor-agent = final.callPackage ./.. {
    inherit fenix frameworks pkgs;
  };
}
