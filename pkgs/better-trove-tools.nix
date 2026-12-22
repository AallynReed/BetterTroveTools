{
  lib,
  src,
  rustPlatform,
  makeWrapper,
  pkg-config,
  aws-lc,
  wayland,
  libxkbcommon,
  libx11,
  libxcursor,
  libxi,
  libxrandr,
  libxcb,
  vulkan-loader,
  libGL,
  dbus,
}:

let
  appVersion = (lib.importJSON ../metadata.json).APP_VERSION;

  # winit, wgpu, xkbcommon and rfd dlopen these, so they have to be on LD_LIBRARY_PATH.
  runtimeLibs = [
    wayland
    libxkbcommon
    libx11
    libxcursor
    libxi
    libxrandr
    libxcb
    vulkan-loader
    libGL
    dbus
  ];
in
rustPlatform.buildRustPackage (finalAttrs: {
  pname = "better-trove-tools";
  version = appVersion;

  inherit src;
  cargoLock = {
    lockFile = ../Cargo.lock;
    outputHashes."trove-binfab-0.2.0" = "sha256-fgpEKVssX1HpqIEke+SS+pn43QILF/3KoDPIMKqUoaw=";
  };

  nativeBuildInputs = [
    pkg-config
    makeWrapper
  ];
  buildInputs = runtimeLibs ++ [ aws-lc ];

  cargoBuildFlags = [ "-p" "btt-native" ];

  # btt-core's tests run in CI; several need a Trove install or the network.
  doCheck = false;

  # The binary reads its resources from its own folder, so it lives beside them in lib/.
  postInstall = ''
    lib=$out/lib/better-trove-tools
    mkdir -p $lib/web/assets $out/share/applications
    mv $out/bin/BetterTroveTools $lib/
    cp -r data metadata.json LICENSE NOTICE $lib/
    for dir in data locale images gems; do
      cp -r web/assets/$dir $lib/web/assets/
    done
    makeWrapper $lib/BetterTroveTools $out/bin/BetterTroveTools \
      --prefix LD_LIBRARY_PATH : "${lib.makeLibraryPath runtimeLibs}"
    install -m 644 native/packaging/linux/BetterTroveTools.desktop $out/share/applications/
    for size in 32 128; do
      install -D -m 644 native/assets/icons/''${size}x''${size}.png $out/share/icons/hicolor/''${size}x''${size}/apps/BetterTroveTools.png
    done
  '';

  meta = {
    description = "Offline-capable suite of utilities for players and modders of the game Trove";
    homepage = "https://github.com/AallynReed/BetterTroveTools";
    changelog = "https://github.com/AallynReed/BetterTroveTools/releases/tag/${finalAttrs.version}";
    license = lib.licenses.gpl3Plus;
    mainProgram = "BetterTroveTools";
    platforms = lib.platforms.linux;
    maintainers = with lib.maintainers; [ ];
  };
})
