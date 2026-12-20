#!/usr/bin/env bash
# Build a pinned 32-bit Windows D7VK ddraw.dll for the Recoil backend PoC.
# This script never installs into Wine, changes a prefix, or touches the Recoil repo.
set -Eeuo pipefail

readonly D7VK_REPO="https://github.com/WinterSnowfall/d7vk.git"
readonly D7VK_COMMIT="73b8daf0afc884113c176c578d36f0c4c427a53a"
readonly WORK_ROOT="${RECOIL_D7VK_BUILD_ROOT:-${XDG_CACHE_HOME:-$HOME/.cache}/recoil-d7vk}"
readonly SOURCE_DIR="${WORK_ROOT}/src"
readonly BUILD_DIR="${WORK_ROOT}/build-win32"
readonly OUTPUT_DIR="${RECOIL_D7VK_OUTPUT_DIR:-${WORK_ROOT}/output}"
readonly CROSS_FILE="${SOURCE_DIR}/build-win32.txt"

die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
need() { command -v "$1" >/dev/null 2>&1 || die "Missing required command: $1"; }

need git
need meson
need ninja
need i686-w64-mingw32-gcc
need i686-w64-mingw32-g++
need i686-w64-mingw32-ar
need i686-w64-mingw32-strip
need i686-w64-mingw32-windres
need i686-w64-mingw32-objdump

mkdir -p "$WORK_ROOT" "$OUTPUT_DIR"

if [[ ! -d "${SOURCE_DIR}/.git" ]]; then
  git clone --filter=blob:none "$D7VK_REPO" "$SOURCE_DIR"
fi

origin_url="$(git -C "$SOURCE_DIR" remote get-url origin)"
[[ "$origin_url" == "$D7VK_REPO" ]] || die "Unexpected D7VK origin: $origin_url"

git -C "$SOURCE_DIR" fetch origin "$D7VK_COMMIT"
git -C "$SOURCE_DIR" checkout --detach "$D7VK_COMMIT"
git -C "$SOURCE_DIR" submodule update --init --recursive
if git -C "$SOURCE_DIR" submodule status --recursive | grep -Eq '^[+-U]'; then
  die "One or more D7VK submodules are not at their pinned revisions"
fi

actual_commit="$(git -C "$SOURCE_DIR" rev-parse HEAD)"
[[ "$actual_commit" == "$D7VK_COMMIT" ]] || die "Pinned source mismatch: expected $D7VK_COMMIT, got $actual_commit"

[[ -f "$CROSS_FILE" ]] || die "D7VK's pinned source tree is missing build-win32.txt"

# D7VK's ddraw.dll statically links its modified DXVK D3D9/Vulkan backend.
# Do not build or install a separate d3d9.dll. Disable unrelated API DLLs.
if [[ -f "$BUILD_DIR/meson-private/coredata.dat" ]]; then
  meson setup --reconfigure "$BUILD_DIR" "$SOURCE_DIR" \
    --cross-file "$CROSS_FILE" \
    --buildtype release \
    --prefix "${OUTPUT_DIR}/install" \
    --libdir lib \
    -Denable_ddraw=true \
    -Denable_d3d9=true \
    -Denable_d3d8=false \
    -Denable_d3d10=false \
    -Denable_d3d11=false \
    -Denable_dxgi=false \
    --wrap-mode=default
else
  meson setup "$BUILD_DIR" "$SOURCE_DIR" \
    --cross-file "$CROSS_FILE" \
  --buildtype release \
  --prefix "${OUTPUT_DIR}/install" \
  --libdir lib \
  -Denable_ddraw=true \
  -Denable_d3d9=true \
  -Denable_d3d8=false \
  -Denable_d3d10=false \
  -Denable_d3d11=false \
  -Denable_dxgi=false \
    --wrap-mode=default
fi

meson compile -C "$BUILD_DIR"

mapfile -t candidates < <(find "$BUILD_DIR" -type f \( -iname 'ddraw.dll' -o -iname 'ddraw-*.dll' \) -print)
(( ${#candidates[@]} > 0 )) || die "Build completed but no ddraw DLL was found under $BUILD_DIR"

selected=""
for candidate in "${candidates[@]}"; do
  if [[ "$(basename "$candidate" | tr '[:upper:]' '[:lower:]')" == "ddraw.dll" ]]; then
    selected="$candidate"
    break
  fi
done
[[ -n "$selected" ]] || selected="${candidates[0]}"

install -m 0644 "$selected" "${OUTPUT_DIR}/ddraw.dll"

machine_info="$(i686-w64-mingw32-objdump -f "${OUTPUT_DIR}/ddraw.dll")"
grep -qi 'file format pei-i386' <<<"$machine_info" || die "D7VK output is not a 32-bit i386 PE DLL"
exports="$(i686-w64-mingw32-objdump -p "${OUTPUT_DIR}/ddraw.dll")"
for symbol in DirectDrawCreate DirectDrawCreateEx DirectDrawCreateClipper; do
  grep -q "$symbol" <<<"$exports" || die "D7VK output is missing export: $symbol"
done

printf '\nD7VK build complete\n'
printf '  Commit:  %s\n' "$actual_commit"
printf '  DLL:     %s\n' "${OUTPUT_DIR}/ddraw.dll"
printf '  Machine: %s\n' "$(grep -i 'file format' <<<"$machine_info" | head -1)"
printf '  SHA256:  %s\n' "$(sha256sum "${OUTPUT_DIR}/ddraw.dll" | awk '{print $1}')"
printf '\nThe modified DXVK D3D9 backend is statically linked into ddraw.dll.\n'
printf 'No Wine prefix, registry, game files, or Recoil workspace files were changed.\n'
