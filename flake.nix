{
  description = "Elysian Realm — reproducible devShells and separated dependency build roots";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay.url = "github:oxalica/rust-overlay";
    rust-overlay.inputs.nixpkgs.follows = "nixpkgs";
    crane.url = "github:ipetkov/crane";

    # Optional M6 Stars upstream toolchain pins (never forked in-repo;
    # default devShells, packages, and CI remain on platform defaults).
    elymalloc = {
      url = "github:tyler274/ElyMalloc/cce11466569646e4e1f7afe9b44c6c80dd613b9f";
      flake = false;
    };
    # Linux native linker (default in Nix devShells; platform defaults
    # remain untouched on macOS, Windows, and wasm32-unknown-unknown).
    elyld = {
      url = "github:tyler274/ElyLD/3f3c20c8f9c0157023f149e38f55ef60b7bdf5b4";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, rust-overlay, crane, elymalloc, elyld }:
    let
      m6Pins = {
        elymalloc = {
          repo = "tyler274/ElyMalloc";
          branch = "main3";
          rev = "cce11466569646e4e1f7afe9b44c6c80dd613b9f";
          src = elymalloc;
        };
        elyld = {
          repo = "tyler274/ElyLD";
          branch = "main";
          rev = "3f3c20c8f9c0157023f149e38f55ef60b7bdf5b4";
          src = elyld;
        };
      };

      supportedSystems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      forAllSystems = f:
        nixpkgs.lib.genAttrs supportedSystems (system: f system);

      mkPkgs = system:
        import nixpkgs {
          inherit system;
          overlays = [ rust-overlay.overlays.default ];
        };

      mkToolchain = pkgs:
        pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

      mkLinuxGuiLibs = pkgs:
        pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux (with pkgs; [
          fontconfig.lib
          libxkbcommon
          wayland
          libx11
          libxcursor
          libxi
          libxrandr
          vulkan-loader
          alsa-lib
          udev
        ]);

      # Separated dependency build roots:
      # Third-party crates are compiled once per target (`deps-native`, `deps-wasm`)
      # via `crane.buildDepsOnly`. Workspace source edits invalidate only the
      # leaf workspace derivation instead of recompiling Bevy or other dependencies.
      mkPackages = system:
        let
          pkgs = mkPkgs system;
          rustToolchain = mkToolchain pkgs;
          craneLib = (crane.mkLib pkgs).overrideToolchain rustToolchain;
          src = craneLib.cleanCargoSource ./.;
          linuxGuiLibs = mkLinuxGuiLibs pkgs;

          nativeCommon = {
            inherit src;
            strictDeps = true;
            pname = "elysian-realm";
            version = "0.1.0";
          };

          wasmCommon = nativeCommon // {
            CARGO_BUILD_TARGET = "wasm32-unknown-unknown";
            doCheck = false;
          };

          deps-native = craneLib.buildDepsOnly nativeCommon;
          deps-wasm = craneLib.buildDepsOnly wasmCommon;

          elysian-smoke = craneLib.buildPackage (nativeCommon // {
            cargoArtifacts = deps-native;
            pname = "elysian-smoke";
            cargoExtraArgs = "-p elysian-smoke";
          });

          ef-game-app = craneLib.buildPackage (nativeCommon // {
            cargoArtifacts = deps-native;
            pname = "ef-game-app";
            cargoExtraArgs = "-p ef-game-app";
          });

          ef-game-app-gui = craneLib.buildPackage (nativeCommon // {
            cargoArtifacts = deps-native;
            pname = "ef-game-app-gui";
            cargoExtraArgs = "-p ef-game-app --features native-window";
            nativeBuildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
              pkgs.makeWrapper
            ];
            postFixup = pkgs.lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
              wrapProgram $out/bin/ef-game-app \
                --prefix LD_LIBRARY_PATH : "${pkgs.lib.makeLibraryPath linuxGuiLibs}"
            '';
          });

          ef-cli = craneLib.buildPackage (nativeCommon // {
            cargoArtifacts = deps-native;
            pname = "ef-cli";
            cargoExtraArgs = "-p ef-engine-mcp --bin ef-cli";
          });
        in
        {
          inherit deps-native deps-wasm elysian-smoke ef-game-app ef-game-app-gui ef-cli;
          default = elysian-smoke;
        };

      mkApps = system:
        let
          pkgs = mkPkgs system;
          packages = mkPackages system;
          guiApp = {
            type = "app";
            program = "${packages.ef-game-app-gui}/bin/ef-game-app";
          };
        in
        {
          inherit (pkgs.lib.optionalAttrs true {
            ef-game-app-gui = guiApp;
            default = guiApp;
          }) ef-game-app-gui default;
        };

      mkDevShells = system:
        let
          pkgs = mkPkgs system;
          rustToolchain = mkToolchain pkgs;

          elyldPkg = pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            pkg = elyld.packages.${system}.elyld-unwrapped;
          };

          linuxElyldPackages = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [
            elyldPkg.pkg
          ];

          linuxElyldEnv =
            if system == "x86_64-linux" then {
              CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = "clang";
              CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=--ld-path=${elyldPkg.pkg}/bin/elyld";
            } else if system == "aarch64-linux" then {
              CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER = "clang";
              CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=--ld-path=${elyldPkg.pkg}/bin/elyld";
            } else { };

          basePackages = (with pkgs; [
            rustToolchain
            clang
            lld
            python3
            mdbook
            lychee
            cargo-deny
            wasm-bindgen-cli
            binaryen
            pkg-config
            git
          ]) ++ linuxElyldPackages;

          linuxGuiLibs = mkLinuxGuiLibs pkgs;

          linuxGuiEnv = pkgs.lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
            LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath linuxGuiLibs;
          };

          mkShellWithProfile = profile: extraPackages: extraEnv:
            pkgs.mkShell ({
              name = "elysian-realm-${profile}";
              packages = basePackages ++ extraPackages;
              ELYSIAN_DEV_SHELL = "1";
              ELYSIAN_SHELL_PROFILE = profile;
            } // linuxElyldEnv // extraEnv);
        in
        {
          default = mkShellWithProfile "default" linuxGuiLibs linuxGuiEnv;
          agent = mkShellWithProfile "agent" [ ] { };
          # Optional M6 Stars evaluation shell exposing the pinned upstream
          # ElyMalloc and ElyLD source trees without altering default builds.
          m6 = mkShellWithProfile "m6"
            (pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.bubblewrap ])
            {
              ELYSIAN_ELYMALLOC_REV = m6Pins.elymalloc.rev;
              ELYSIAN_ELYMALLOC_SRC = "${elymalloc}";
              ELYSIAN_ELYLD_REV = m6Pins.elyld.rev;
              ELYSIAN_ELYLD_SRC = "${elyld}";
            };
        };
    in
    {
      lib = {
        inherit m6Pins;
      };
      packages = forAllSystems mkPackages;
      apps = forAllSystems mkApps;
      devShells = forAllSystems mkDevShells;
    };
}
