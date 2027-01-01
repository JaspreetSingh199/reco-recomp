#!/usr/bin/env fish
# Private i686 dependency bootstrap and Cargo test runner for CachyOS/Arch.
# User-run only; no sudo, system writes, git changes or retail file access.
function fail
    echo "native_deps: $argv" >&2
    exit 1
end

set -l runtime (path resolve (dirname (status filename))/..)
set -l prefix "$HOME/.local/recoil-deps32"
set -l action --check
if test (count $argv) -gt 0
    set action $argv[1]
    set -e argv[1]
end
if contains -- "$action" --help -h
    echo 'Usage: native_deps.fish --setup | --check | --test [Cargo test args] | --test-hardware [Cargo test args]'
    exit 0
end
contains -- "$action" --setup --check --test --test-hardware; or fail 'Unknown action; use --help.'
if contains -- "$action" --setup --check
    test (count $argv) -eq 0; or fail 'Unexpected arguments.'
end
test (uname -m) = x86_64; or fail 'This helper targets x86_64 -> i686 on Arch/CachyOS.'
test -d /usr/lib32; or fail 'Missing /usr/lib32; see root requirements.txt.'

for tool in gcc ar pkg-config file mktemp
    type -q $tool; or fail "Missing $tool; see root requirements.txt."
end

# Do not accidentally use native x86_64 .pc files or linker cache.
set -gx PKG_CONFIG_PATH "$prefix/lib/pkgconfig"
set -gx PKG_CONFIG_LIBDIR /usr/lib32/pkgconfig:/usr/share/pkgconfig
set -gx PKG_CONFIG_ALLOW_CROSS 1
set -gx LD_LIBRARY_PATH "$prefix/lib:/usr/lib32"
set -gx LIBRARY_PATH "$prefix/lib:/usr/lib32"
set -gx CC gcc
set -gx AR ar

# Real compile/link/load without starting SDL, opening audio or a display.
# --no-as-needed ensures libraries are actually included in the ELF.
function probe_link
    set -l flags
    set -l headers
    for package in $argv
        switch $package
            case sdl2
                set -a headers '#define SDL_MAIN_HANDLED' '#include <SDL.h>'
            case egl
                set -a headers '#include <EGL/egl.h>'
            case glesv2
                set -a headers '#include <GLES2/gl2.h>'
            case fontconfig
                set -a headers '#include <fontconfig/fontconfig.h>'
            case freetype2
                set -a headers '#include <ft2build.h>' '#include FT_FREETYPE_H'
        end
    end
    if test (count $argv) -gt 0
        set -l metadata (pkg-config --cflags --libs $argv)
        or return 1
        set flags (string split -n ' ' -- $metadata)
    end
    set -l scratch (mktemp -d)
    or return 1
    printf '%s\n' $headers 'int main(void) { return 0; }' | gcc -m32 -x c - -x none -Wl,--no-as-needed $flags -o "$scratch/probe"
    set -l result $status
    if test $result -eq 0
        file "$scratch/probe"
        "$scratch/probe"
        set result $status
    end
    rm -f "$scratch/probe"
    rmdir "$scratch"
    return $result
end

probe_link; or fail 'GCC -m32 cannot link/run; install the 32-bit libc/GCC prerequisites.'

function bootstrap_sdl --argument-names prefix
    for tool in curl sha256sum tar make
        type -q $tool; or fail "Missing $tool; see root requirements.txt."
    end
    set -l cache "$HOME/.cache/recoil-deps32"
    mkdir -p "$cache" "$prefix"; or fail 'Cannot create private directories.'
    set -l work (mktemp -d "$cache/SDL2-2.32.10.XXXXXX")
    or fail 'Cannot create source build directory.'
    set -l archive SDL2-2.32.10.tar.gz
    cd "$work"; or fail 'Cannot enter source build directory.'
    echo "Building upstream SDL2 in $work"
    curl --fail --location --proto '=https' --tlsv1.2 --retry 2 \
        "https://www.libsdl.org/release/$archive" -o "$archive"
    or fail 'SDL2 download failed.'
    printf '%s  %s\n' 5f5993c530f084535c65a6879e9b26ad441169b3e25d789d83287040a9ca5165 "$archive" | sha256sum -c -
    or fail 'SDL2 archive checksum mismatch; refusing to build.'
    tar -xzf "$archive"; or fail 'Cannot extract SDL2.'
    cd SDL2-2.32.10; or fail 'Unexpected archive layout.'
    # Use the 32-bit compiler/linker for all configure checks.
    # The optional desktop/audio backends depend on installed i686 libraries.
    env CC=gcc CXX=g++ CFLAGS=-m32 CXXFLAGS=-m32 LDFLAGS=-m32 \
        PKG_CONFIG_PATH= PKG_CONFIG_LIBDIR="$PKG_CONFIG_LIBDIR" \
        ./configure --prefix="$prefix" --libdir="$prefix/lib" --enable-shared --disable-static
    or fail 'SDL2 configure failed; see config.log and requirements.txt.'
    make -j4; or fail 'SDL2 build failed; inspect the preceding compiler error.'
    make install; or fail 'SDL2 private-prefix install failed.'
    echo "SDL2 installed in $prefix (source/build retained at $work)."
end

if test "$action" = --setup
    if pkg-config --exists sdl2; and probe_link sdl2
        echo 'Existing SDL2 passes the i686 link/load check; no download required.'
    else
        bootstrap_sdl "$prefix"
    end
end

pkg-config --exists sdl2; or fail 'Missing i686 sdl2.pc; run --setup after installing prerequisites.'
echo "SDL2 version: "(pkg-config --modversion sdl2)
echo "SDL2 library directory: "(pkg-config --variable=libdir sdl2)
probe_link sdl2; or fail 'SDL2 cannot link/load as i686; inspect .pc paths and installed libraries.'

set -l features interactive,d3d2-prototype
if test "$action" = --test-hardware
    pkg-config --exists egl glesv2; or fail 'Missing 32-bit EGL/GLESv2 development metadata.'
    probe_link egl glesv2; or fail 'EGL/GLESv2 cannot link/load as i686.'
    set features interactive,d3d2-gpu-test
    if pkg-config --exists fontconfig freetype2
        probe_link fontconfig freetype2; or fail 'Fontconfig/FreeType cannot link/load as i686.'
        set features "$features,system-fonts"
    else
        echo 'Optional system fonts unavailable; hardware tests use bitmap fallback.'
    end
end

if contains -- "$action" --setup --check
    for package in egl glesv2 fontconfig freetype2
        if pkg-config --exists "$package"
            printf '%s: %s (metadata present)\n' "$package" (pkg-config --modversion "$package")
        else
            printf '%s: missing (optional for baseline interactive)\n' "$package"
        end
    end
    echo 'Required i686 toolchain and SDL2 link/load checks passed.'
    exit 0
end

type -q cargo; or fail 'Install Rust/Cargo and its i686 target.'
cd "$runtime/.."; or fail 'Cannot enter repository.'
# Separate from prior direct Cargo invocations that may have cached host flags.
# Each invocation supplies the same architecture-specific environment.
exec cargo test --locked --manifest-path "$runtime/Cargo.toml" \
    --target i686-unknown-linux-gnu --target-dir "$runtime/target/native-validation" \
    --features "$features" $argv
