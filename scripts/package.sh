#!/usr/bin/env bash
# Builds the player's download into dist/ (docs/development.md, "Packaging"):
#   macOS: ReRBR.app (the launcher, the viewer and rbr-standalone), ad-hoc signed, in ReRBR-<version>-macos.dmg;
#   Linux: ReRBR-<version>-<arch>.AppImage (and .zsync with embedded gh-releases-zsync update info when zsyncmake is
#   installed), with the xkbcommon libraries of the system it is built on as a fallback;
#   Windows (Git Bash, MSVC): ReRBR-<version>-windows-x86_64.zip, the three .exe files and Microsoft's DXC
#   (dxcompiler.dll and its licences) in a ReRBR folder.
# All link SDL3 in, built from source (needs cmake), so nothing else needs installing.
# The build is `cargo build --profile play` ($CARGO_TARGET_DIR is honoured). The version is the launcher's.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/crates/rbr-launcher/Cargo.toml" | head -n 1)
target=${CARGO_TARGET_DIR:-$root/target}
dist=$root/dist
bins=(rerbr viewer rbr-standalone)
# The oldest macOS the app runs on: rustc, and cmake for SDL3, build for it.
export MACOSX_DEPLOYMENT_TARGET=11.0

build() {
    (cd "$root" && cargo build --profile play -p rbr-launcher -p rbr-render -p rbr-standalone \
        --bin rerbr --bin viewer --bin rbr-standalone --features rbr-input/sdl-static)
}

macos() {
    # SDL3's checks for macOS versions above the deployment target call clang's runtime, which rustc does not link.
    export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=$(clang --print-runtime-dir)/libclang_rt.osx.a"
    build
    local app=$dist/ReRBR.app
    local macos=$app/Contents/MacOS resources=$app/Contents/Resources
    rm -rf "$app"
    mkdir -p "$macos" "$resources"
    # The base layer is compiled into the binaries (`rbr_formats::embedded`); nothing to copy.
    for bin in "${bins[@]}"; do
        cp "$target/play/$bin" "$macos/"
        # Only the system's libraries.
        if otool -L "$macos/$bin" | tail -n +2 | grep -v -e '^\s*/usr/lib/' -e '^\s*/System/'; then
            echo "package.sh: $bin links a library outside the system" >&2
            exit 1
        fi
    done

    cp "$root/scripts/packaging/icon.icns" "$resources/ReRBR.icns"

    # The bundle's versions are numbers only (0.1.0 of 0.1.0-alpha.1); the dmg's name has the whole version.
    cat >"$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>ReRBR</string>
    <key>CFBundleDisplayName</key><string>ReRBR</string>
    <key>CFBundleIdentifier</key><string>org.rerbr.ReRBR</string>
    <key>CFBundleExecutable</key><string>rerbr</string>
    <key>CFBundleIconFile</key><string>ReRBR</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>${version%%-*}</string>
    <key>CFBundleVersion</key><string>${version%%-*}</string>
    <key>LSMinimumSystemVersion</key><string>$MACOSX_DEPLOYMENT_TARGET</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.racing-games</string>
    <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
EOF

    # Ad-hoc signed, inside out (no Developer ID: the README's Install says how to open it the first time).
    for bin in "${bins[@]}"; do
        codesign --force --sign - "$macos/$bin"
    done
    codesign --force --sign - "$app"
    codesign --verify --strict "$app"

    local stage=$dist/dmg
    rm -rf "$stage"
    mkdir -p "$stage"
    cp -R "$app" "$stage/"
    ln -s /Applications "$stage/Applications"
    hdiutil create -quiet -volname "ReRBR $version" -srcfolder "$stage" -ov -format UDZO \
        "$dist/ReRBR-$version-macos.dmg"
    rm -rf "$stage"
    echo "$dist/ReRBR-$version-macos.dmg"
}

# appimagetool and its runtime, and Microsoft's DXC for Windows, pinned by hash.
appimagetool_version=1.9.1
runtime_version=20251108
dxc_version=v1.9.2609
dxc_zip=dxc_2026_09_29.zip
pinned_sum() {
    case $1 in
        appimagetool-x86_64.AppImage) echo ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 ;;
        appimagetool-aarch64.AppImage) echo f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158 ;;
        runtime-x86_64) echo 2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
        runtime-aarch64) echo 00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
        "$dxc_zip") echo ad31b1fc8443175d204f77a611fdb3ef2ec42759bdc2f1167368de24a4a7e7f1 ;;
        *) echo "package.sh: no pinned download for $1" >&2; exit 1 ;;
    esac
}

fetch() {
    local name=$1 url=$2 path=$target/package-downloads/$1 sum
    sum=$(pinned_sum "$name")
    if [[ ! -f $path ]] || ! echo "$sum  $path" | sha256sum -c --quiet - 2>/dev/null; then
        mkdir -p "$target/package-downloads"
        curl -sSfL -o "$path.part" "$url"
        echo "$sum  $path.part" | sha256sum -c --quiet -
        mv "$path.part" "$path"
        chmod +x "$path"
    fi
    echo "$path"
}

linux() {
    local arch
    arch=$(uname -m)
    build
    local appdir=$dist/ReRBR.AppDir
    rm -rf "$appdir"
    mkdir -p "$appdir/usr/bin" "$appdir/usr/lib" "$appdir/usr/share/rerbr" \
        "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps"
    # The base layer is compiled into the binaries (`rbr_formats::embedded`); nothing to copy.
    for bin in "${bins[@]}"; do
        cp "$target/play/$bin" "$appdir/usr/bin/"
    done
    # winit loads libxkbcommon-x11 by name on X11 and panics without it, and a bare system has none (the AppImage
    # catalog's test, Ubuntu 22.04). With it go libxkbcommon, built from the same source, and the libxcb-xkb it
    # needs, and their licences. AppRun takes them only where the system has none. Every other library is the
    # system's.
    local lib
    for lib in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
        cp -L "$(cc -print-file-name="$lib")" "$appdir/usr/lib/"
    done
    cp "$root/scripts/packaging/libxkbcommon-LICENSE" "$root/scripts/packaging/libxcb-COPYING" "$appdir/usr/lib/"
    cp "$root/scripts/packaging/AppRun" "$appdir/AppRun"
    cp "$root/scripts/packaging/icon.png" "$appdir/rerbr.png"
    cp "$root/scripts/packaging/icon-256.png" "$appdir/usr/share/icons/hicolor/256x256/apps/rerbr.png"
    ln -s rerbr.png "$appdir/.DirIcon"
    cat >"$appdir/rerbr.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=ReRBR
Comment=Richard Burns Rally with NGP physics, reimplemented
Exec=rerbr
Icon=rerbr
Categories=Game;Simulation;
Terminal=false
StartupWMClass=rerbr
X-AppImage-Version=$version
EOF
    cp "$appdir/rerbr.desktop" "$appdir/usr/share/applications/rerbr.desktop"
    local tool runtime
    tool=$(fetch "appimagetool-$arch.AppImage" \
        "https://github.com/AppImage/appimagetool/releases/download/$appimagetool_version/appimagetool-$arch.AppImage")
    runtime=$(fetch "runtime-$arch" \
        "https://github.com/AppImage/type2-runtime/releases/download/$runtime_version/runtime-$arch")
    # Without FUSE (containers, CI) appimagetool runs extracted. A copy without the AppImage magic in its ELF header
    # (bytes 8-10), which emulated x86_64 (Docker on Apple silicon) refuses to execute.
    cp "$tool" "$tool.run"
    printf '\0\0\0' | dd of="$tool.run" bs=1 seek=8 conv=notrunc status=none
    local tool_run runtime_abs out_name
    tool_run=$(readlink -f "$tool.run")
    runtime_abs=$(readlink -f "$runtime")
    out_name=ReRBR-$version-$arch.AppImage
    local repo_slug=${GITHUB_REPOSITORY:-JodusNodus/rerbr}
    local default_update_info="gh-releases-zsync|${repo_slug%%/*}|${repo_slug#*/}|latest|ReRBR-*-$arch.AppImage.zsync"
    local update_info=${APPIMAGE_UPDATE_INFO-$default_update_info}
    local tool_args=(--no-appstream --runtime-file "$runtime_abs")
    if [[ -n $update_info && $update_info != none ]]; then
        if command -v zsyncmake >/dev/null 2>&1; then
            tool_args+=(-u "$update_info")
        elif [[ -n ${CI:-} ]]; then
            echo "package.sh: zsyncmake is required in CI to embed AppImage update info" >&2
            exit 1
        else
            echo "package.sh: zsyncmake not found; building without AppImage update info" >&2
        fi
    fi
    # Run inside $dist so appimagetool writes any generated .zsync file beside the AppImage.
    (
        cd "$dist"
        APPIMAGE_EXTRACT_AND_RUN=1 ARCH=$arch "$tool_run" "${tool_args[@]}" "$appdir" "$out_name"
    )
    rm -rf "$appdir"
    echo "$dist/$out_name"
    if [[ -f $dist/$out_name.zsync ]]; then
        echo "$dist/$out_name.zsync"
    fi
}

windows() {
    # The C runtime linked in too, so players need no Visual C++ redistributable. SDL3's cmake build picks its runtime
    # from CMAKE_MSVC_RUNTIME_LIBRARY, not the /MT the cmake crate passes, so a toolchain file sets it.
    export RUSTFLAGS="${RUSTFLAGS:-} -C target-feature=+crt-static"
    CMAKE_TOOLCHAIN_FILE_x86_64_pc_windows_msvc=$(cygpath -m "$root/scripts/packaging/windows-static-crt.cmake")
    export CMAKE_TOOLCHAIN_FILE_x86_64_pc_windows_msvc
    # The launcher may replace its own folder's files with a newer release's (crates/rbr-launcher/src/update/install.rs).
    export RERBR_PACKAGE=1
    build
    local folder=$dist/ReRBR zip=ReRBR-$version-windows-x86_64.zip
    rm -rf "$folder" "$dist/$zip"
    mkdir -p "$folder"
    # The base layer is compiled into the binaries (`rbr_formats::embedded`); nothing to copy.
    for bin in "${bins[@]}"; do
        cp "$target/play/$bin.exe" "$folder/"
    done
    # DXC beside the programs: wgpu takes it over FXC when it finds it, and FXC's shaders crash WARP, the software
    # D3D12 of a PC or VM without a GPU, in live mode (notes/renderer.md). dxil.dll is not needed.
    local zip_dxc unpacked=$target/package-downloads/dxc
    zip_dxc=$(fetch "$dxc_zip" "https://github.com/microsoft/DirectXShaderCompiler/releases/download/$dxc_version/$dxc_zip")
    rm -rf "$unpacked"
    powershell -NoProfile -Command "Expand-Archive -Path '$(cygpath -w "$zip_dxc")' -DestinationPath '$(cygpath -w "$unpacked")'"
    cp "$unpacked/bin/x64/dxcompiler.dll" "$folder/"
    for licence in LICENSE-LLVM.txt LICENCE-MIT.txt LICENSE-MS.txt; do
        cp "$unpacked/$licence" "$folder/dxcompiler-$licence"
    done
    (cd "$dist" && powershell -NoProfile -Command "Compress-Archive -Path ReRBR -DestinationPath $zip")
    rm -rf "$folder"
    echo "$dist/$zip"
}

mkdir -p "$dist"
case $(uname -s) in
    Darwin) macos ;;
    Linux) linux ;;
    MINGW* | MSYS*) windows ;;
    *) echo "package.sh: macOS, Linux or Windows (Git Bash) only" >&2; exit 1 ;;
esac
