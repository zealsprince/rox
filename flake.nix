{
  description = "rox - a desktop music player for large, carefully tagged local libraries";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    # nixpkgs 26.11 dropped x86_64-darwin and refuses to evaluate for it; 26.05 still builds it.
    nixpkgs-x86_64-darwin.url = "github:NixOS/nixpkgs/nixpkgs-26.05-darwin";
    # Has the Rust version rust-toolchain.toml names. Raising it there can need this input updated.
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      nixpkgs-x86_64-darwin,
      rust-overlay,
    }:
    let
      lib = nixpkgs.lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      pkgsFor =
        system:
        (if system == "x86_64-darwin" then nixpkgs-x86_64-darwin else nixpkgs).legacyPackages.${system};
      forEachSystem = f: lib.genAttrs systems (system: f (pkgsFor system));

      # gpui and glutin dlopen these at runtime on Linux, so nothing links them at build time.
      runtimeLibs =
        pkgs: with pkgs; [
          vulkan-loader
          wayland
          libxkbcommon
          libglvnd
        ];

      linuxBuildInputs =
        pkgs: with pkgs; [
          wayland
          libxkbcommon
          libxcb
          libx11

          vulkan-loader

          libglvnd

          fontconfig
          freetype

          alsa-lib

          openssl
          zlib
        ];

      # Versions and tarball checksums are duplicated from scripts/vendor-gpui.sh's crates table:
      # bump both together.
      vendoredCrates = {
        gpui = {
          version = "0.2.2";
          sha256 = "979b45cfa6ec723b6f42330915a1b3769b930d02b2d505f9697f8ca602bee707";
        };
        gpui-component = {
          version = "0.5.1";
          sha256 = "d021d46b4088d3d93a57ccdf443da85695a77272108caca2f6fe5369f584966a";
        };
        blade-graphics = {
          version = "0.7.1";
          sha256 = "e71cfb73b98eb9f58ee84048aa1bdf4e7497fd20c141b57523499fa066b48fed";
        };
        souvlaki = {
          version = "0.8.3";
          sha256 = "5855c8f31521af07d896b852eaa9eca974ddd3211fc2ae292e58dda8eb129bc8";
        };
      };

      crateTarball =
        pkgs: name:
        let
          inherit (vendoredCrates.${name}) version sha256;
        in
        pkgs.fetchurl {
          url = "https://static.crates.io/crates/${name}/${name}-${version}.crate";
          inherit sha256;
        };

      vendoredCrate =
        pkgs: name:
        pkgs.stdenvNoCC.mkDerivation {
          name = "${name}-${vendoredCrates.${name}.version}-patched";
          src = crateTarball pkgs name;
          unpackCmd = ''tar -xzf "$curSrc"'';

          patches = lib.optionals (builtins.pathExists ./patches/${name}) (
            lib.filesystem.listFilesRecursive ./patches/${name}
          );

          patchFlags = [
            "-p1"
            "-F0"
          ];
          dontConfigure = true;
          dontBuild = true;
          installPhase = "cp -r . $out";
        };

      # Commits and codeload tarball checksums are duplicated from scripts/vendor-projectm.sh:
      # bump both together.
      projectmSources = {
        projectm = {
          commit = "88f23c76743a38c6d8456a8c354c62186270f661";
          sha256 = "4b6bf022dafbb8eba86bb150bd46e7fabc175ab2cc9279e521b30dd980f1ec70";
        };
        projectm-eval = {
          commit = "22fb0cfd8f2dfbcd2b68f2443e7f44e19b32c09a";
          sha256 = "48002253353392393a1a5a4d2b0fc04497cfff774f3a9df084ef5078aa4f28ee";
        };
      };

      # The tarballs the script downloads, for the dev shell to hand it from the store.
      projectmTarball =
        pkgs: repo:
        let
          inherit (projectmSources.${repo}) commit sha256;
        in
        pkgs.fetchurl {
          name = "${repo}-${commit}.tar.gz";
          url = "https://codeload.github.com/projectM-visualizer/${repo}/tar.gz/${commit}";
          inherit sha256;
        };

      # The build needs vendor/projectm-eval, from fetchSubmodules, since
      # ENABLE_SYSTEM_PROJECTM_EVAL is off.
      projectmSrc =
        pkgs:
        pkgs.applyPatches {
          name = "projectm-88f23c76-patched";
          src = pkgs.fetchFromGitHub {
            owner = "projectM-visualizer";
            repo = "projectm";
            rev = projectmSources.projectm.commit;
            fetchSubmodules = true;
            hash = "sha256-vWVT5SF6SueykBX0NM5LLJGwWzxXsXzis2uMorBmN9w=";
          };
          patches = lib.filesystem.listFilesRecursive ./patches/projectm;
          patchFlags = [
            "-p1"
            "-F0"
          ];
        };

      # Linux only: on macOS gpui's build script compiles Metal shaders with
      # Apple's toolchain, which nix can't ship. Use the dev shell there.
      mkRox =
        pkgs:
        let
          gpui = vendoredCrate pkgs "gpui";
          gpuiComponent = vendoredCrate pkgs "gpui-component";
          bladeGraphics = vendoredCrate pkgs "blade-graphics";
          souvlaki = vendoredCrate pkgs "souvlaki";
          projectm = projectmSrc pkgs;
        in
        lib.makeOverridable (
          # Service identities build.rs bakes in, public already: the binary carries them. The nix
          # channel's Last.fm pair and AcoustID key revoke independently of the release workflow's.
          {
            lastfmApiKey ? "88e26d5b524f6a7b61734350d32afc32",
            lastfmApiSecret ? "51ece542496dc6b5641eb3feb2735f3b",
            discordApplicationId ? "1531533372051030036",
            acoustidClientKey ? "NM7UnN9N7Z",
          }:
          pkgs.rustPlatform.buildRustPackage {
            pname = "rox";
            version = (lib.importTOML ./Cargo.toml).workspace.package.version;
            src = self;

            env = {
              LASTFM_API_KEY = lastfmApiKey;
              LASTFM_API_SECRET = lastfmApiSecret;
              DISCORD_APPLICATION_ID = discordApplicationId;
              ACOUSTID_CLIENT_KEY = acoustidClientKey;
            };

            cargoLock.lockFile = ./Cargo.lock;

            cargoBuildFlags = [
              "--package"
              "rox"
              "--package"
              "rox-mcp"
            ];

            postPatch = ''
              mkdir -p vendor
              cp -r ${gpui} vendor/gpui
              cp -r ${gpuiComponent} vendor/gpui-component
              cp -r ${bladeGraphics} vendor/blade-graphics
              cp -r ${souvlaki} vendor/souvlaki
              cp -r ${projectm} vendor/projectm
              chmod -R u+w vendor/projectm
            '';

            nativeBuildInputs = [
              pkgs.pkg-config

              pkgs.cmake
            ];
            # nixpkgs' cargoSetupHook forces -sys crates onto system libs, so libsqlite3-sys and
            # libgit2-sys stop bundling theirs and need them here.
            buildInputs = linuxBuildInputs pkgs ++ [
              pkgs.sqlite
              pkgs.libgit2
            ];

            # The fixup phase's rpath shrink would strip the dlopened libs, so append after it runs.
            postFixup = ''
              patchelf --add-rpath ${lib.makeLibraryPath (runtimeLibs pkgs)} $out/bin/rox
            '';

            postInstall = ''
              install -Dm644 crates/rox/assets/app/rox.desktop $out/share/applications/rox.desktop
              install -Dm644 crates/rox/assets/app/rox-music.svg $out/share/icons/hicolor/scalable/apps/rox.svg
              install -Dm644 crates/rox/assets/app/rox.png $out/share/pixmaps/rox.png
              install -Dm644 crates/rox/assets/app/rox.metainfo.xml $out/share/metainfo/rox.metainfo.xml
              install -Dm644 crates/rox/assets/app/com.zealsprince.rox.xml $out/share/mime/packages/com.zealsprince.rox.xml
              install -Dm644 -t $out/share/licenses/rox LICENSE licenses/*
            '';

            meta = {
              description = "A desktop music player for large, carefully tagged local libraries";
              homepage = "https://github.com/zealsprince/rox";
              license = lib.licenses.agpl3Only;
              mainProgram = "rox";
              platforms = lib.platforms.linux;
            };
          }
        ) { };
    in
    {
      packages = forEachSystem (
        pkgs:
        lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux (
          let
            rox = mkRox pkgs;
          in
          {
            default = rox;
            inherit rox;
          }
        )
      );

      overlays.default = final: prev: { rox = mkRox final; };

      devShells = forEachSystem (
        pkgs:
        let
          inherit (pkgs) stdenv;
          # One fetch per table entry, as a space-separated list of store paths.
          storePaths = fetch: table: toString (map (fetch pkgs) (lib.attrNames table));
          rustToolchain =
            ((pkgs.extend rust-overlay.overlays.default).rust-bin.fromRustupToolchainFile ./rust-toolchain.toml)
            .override
              {
                extensions = [
                  "clippy"
                  "rust-analyzer"
                  "rust-src"
                  "rustfmt"
                ];
              };
        in
        {
          default = pkgs.mkShell {
            packages =
              with pkgs;
              [
                rustToolchain
                pkg-config

                cmake
              ]

              ++ lib.optionals stdenv.hostPlatform.isLinux ([ pkgs.mold ] ++ linuxBuildInputs pkgs);

            env = {
              # The store's copies of the crate tarballs, so scripts/vendor-gpui.sh vendors a
              # fresh tree without the network.
              ROX_VENDOR_CRATES = storePaths crateTarball vendoredCrates;
              # The same for scripts/vendor-projectm.sh's codeload tarballs.
              ROX_VENDOR_PROJECTM = storePaths projectmTarball projectmSources;
            }
            // lib.optionalAttrs stdenv.hostPlatform.isLinux {
              LD_LIBRARY_PATH = lib.makeLibraryPath (runtimeLibs pkgs);
            };

            shellHook = ''
              ./scripts/vendor-gpui.sh
              ./scripts/vendor-projectm.sh
            ''
            # gpui's build script compiles Metal shaders with `xcrun metal`, which nix can't
            # ship. Xcode 26 needs its toolchain once: xcodebuild -downloadComponent MetalToolchain
            + lib.optionalString stdenv.hostPlatform.isDarwin ''
              # The apple-sdk hook set both to store paths; xcode-select -p echoes DEVELOPER_DIR.
              unset SDKROOT DEVELOPER_DIR
              dev_dir=$(/usr/bin/xcode-select -p 2>/dev/null || true)
              case $dev_dir in
                "" | *CommandLineTools*) dev_dir=/Applications/Xcode.app/Contents/Developer ;;
              esac
              export DEVELOPER_DIR=$dev_dir
              if [ ! -d "$DEVELOPER_DIR" ]; then
                echo "rox: no Xcode at $DEVELOPER_DIR; gpui needs 'xcrun metal' from full Xcode" >&2
              fi
              export PATH=$(printf '%s' "$PATH" | tr ':' '\n' | grep -v xcbuild | paste -sd: -)

              # On Xcode's SDK, nix's clang wrapper stacks two libc++ trees and <cstdint> loses
              # the C integer types, so libprojectM falls back to Boost. Build with Xcode's clang.
              export CC=/usr/bin/clang CXX=/usr/bin/clang++
              export CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER=/usr/bin/clang
              export CARGO_TARGET_X86_64_APPLE_DARWIN_LINKER=/usr/bin/clang
            '';
          };
        }
      );
    };
}
