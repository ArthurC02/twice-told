#!/bin/sh
set -eu
cd "$(dirname -- "$0")"
bin=../plugins/twice-told/skills/twice-told/scripts/bin
hash_of_source() { cat Cargo.toml Cargo.lock rust-toolchain.toml src/*.rs | sha256sum | cut -d' ' -f1; }
if [ "${1:-}" = --check ]; then
  [ "$(cat "$bin/SOURCE")" = "$(hash_of_source)" ] || { echo "the executables were not built from this source; run engine/build.sh" >&2; exit 1; }
  cd "$bin" && exec sha256sum --check --quiet SHA256SUMS
fi
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="${WINDOWS_LINKER:-x86_64-w64-mingw32-clang}"
native() { if command -v cygpath >/dev/null; then cygpath "$1" "$2"; else echo "$2"; fi; }
home=${CARGO_HOME:-$HOME/.cargo}
remap=
maps=
for form in -w -m; do
  for pair in "$home=/cargo" "$PWD=/engine" "$HOME=/home"; do
    from=$(native "$form" "${pair%=*}")
    remap="--remap-path-prefix=$from=${pair##*=} $remap"
    maps="-ffile-prefix-map=$(native -m "${pair%=*}")=${pair##*=} $maps"
  done
done
export RUSTFLAGS="$remap" CFLAGS="$maps"
cargo zigbuild --release --locked --target x86_64-unknown-linux-musl
cargo zigbuild --release --locked --target universal2-apple-darwin
RUSTFLAGS="$remap -C target-feature=+crt-static -C link-arg=-Wl,--no-insert-timestamp" cargo build --release --locked --target x86_64-pc-windows-gnullvm
for built in target/x86_64-unknown-linux-musl/release/twice-told target/universal2-apple-darwin/release/twice-told target/x86_64-pc-windows-gnullvm/release/twice-told.exe; do
  if grep -a -i -q -e "$(basename "$HOME")" -e 'Users[/\\]' "$built"; then echo "$built holds a path of this computer" >&2; exit 1; fi
done
if grep -a -q libunwind.dll target/x86_64-pc-windows-gnullvm/release/twice-told.exe; then echo "the Windows executable needs libunwind.dll" >&2; exit 1; fi
mkdir -p "$bin/linux-x86_64" "$bin/macos-universal" "$bin/windows-x86_64"
cp target/x86_64-unknown-linux-musl/release/twice-told "$bin/linux-x86_64/"
cp target/universal2-apple-darwin/release/twice-told "$bin/macos-universal/"
cp target/x86_64-pc-windows-gnullvm/release/twice-told.exe "$bin/windows-x86_64/"
hash_of_source > "$bin/SOURCE"
cd "$bin" && sha256sum linux-x86_64/twice-told macos-universal/twice-told windows-x86_64/twice-told.exe > SHA256SUMS
