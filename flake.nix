{
  description = "Pick Default App";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      flake-utils,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        overlays = [ (import rust-overlay) ];
        pkgs = import nixpkgs {
          inherit system overlays;
        };
        runtimeLibs = with pkgs; [
          vulkan-loader
          wayland
          libxkbcommon
          xorg.libX11
          xorg.libxcb
          fontconfig
          freetype
        ];
        version = builtins.replaceStrings [ "\n" ] [ "" ] (builtins.readFile ./version);

        pick_def_app = pkgs.rustPlatform.buildRustPackage {
          pname = "pick_def_app";
          version = version;
          src = ./.;

          cargoLock = {
            lockFile = ./Cargo.lock;
            # Run `nix build` once and paste the hash it reports for each git dependency.
            outputHashes = {
              "gpui-linux-look-and-feel-0.1.0" = pkgs.lib.fakeHash;
            };
          };

          nativeBuildInputs = with pkgs; [
            pkg-config
            makeWrapper
          ];

          buildInputs = runtimeLibs;

          postFixup = ''
            wrapProgram $out/bin/pick_def_app \
              --prefix LD_LIBRARY_PATH : ${pkgs.lib.makeLibraryPath runtimeLibs}
          '';
        };
      in
      {
        devShells.default =
          with pkgs;
          mkShell {
            buildInputs = [
              openssl
              pkg-config
              rust-bin.stable.latest.default
            ] ++ runtimeLibs;
            LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs;
          };
        packages.default = pick_def_app;
      }
    );
}
