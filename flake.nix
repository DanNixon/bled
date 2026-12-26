{
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs = {nixpkgs, ...}: let
    system = "x86_64-linux";
    pkgs = import nixpkgs {inherit system;};
  in {
    devShells.${system}.default = pkgs.mkShell {
      packages = with pkgs; [
        # Generic tools
        just

        # Code formatting tools
        alejandra
        typos

        # Rust toolchain
        rustup
        cargo-deny
        flip-link
        probe-rs-tools
        picotool
        wasm-pack
        binaryen
        trunk

        # PCB tools
        kikit
        kicad # (needed for 3D models)

        # CAD tools
        openscad
      ];

      LIBCLANG_PATH = "${pkgs.llvmPackages.libclang.lib}/lib";
    };
  };
}
