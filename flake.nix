{
  inputs.nixpkgs.url = "github:nixos/nixpkgs/nixpkgs-unstable";
  outputs = { nixpkgs, ... }:
  let
    pkgs = nixpkgs.legacyPackages."x86_64-linux";
  in {
    packages."x86_64-linux".default = 
      pkgs.callPackage ./default.nix {};

    devShells.x86_64-linux.default = pkgs.mkShell {
      packages = with pkgs; [
        rustc
        cargo
        pkg-config
        openssl
        rust-analyzer
        lldb_21
        clippy
        rustfmt
      ];
      RUST_SRC_PATH = "${pkgs.rust.packages.stable.rustPlatform.rustLibSrc}";
    };
  };
}

