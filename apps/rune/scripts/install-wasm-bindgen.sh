#!/bin/sh
# Use the same wasm-bindgen CLI as Cargo.lock, including in cross-platform CI.
set -eu
version=0.2.131
case "$(uname -s)-$(uname -m)" in
    Linux-x86_64)
        target=x86_64-unknown-linux-musl
        digest=98086fb6ceb07d67906c476c7d1ea86fa1a0c6b8ccf5d1023acdaf7088fec862 ;;
    Linux-aarch64)
        target=aarch64-unknown-linux-musl
        digest=7fee020e871fe4dc66dbda572e7a12f3d7d8178e026f7f287802d0c44daf5b42 ;;
    Darwin-x86_64)
        target=x86_64-apple-darwin
        digest=562673e35c0bb5932bcf1ee24596156ad6a4e061f6e8661aea9ad93751626dcf ;;
    Darwin-arm64)
        target=aarch64-apple-darwin
        digest=b3aa94863df5fda275ba85dd57b3efbe594adf3112d2c21b869d6621da964c0a ;;
    *)
        exec cargo install --locked wasm-bindgen-cli --version "$version" ;;
esac

dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
name="wasm-bindgen-$version-$target"
curl -fsSL --retry 3 "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$name.tar.gz" -o "$dir/cli.tar.gz"
if command -v sha256sum >/dev/null; then
    echo "$digest  $dir/cli.tar.gz" | sha256sum -c -
else
    echo "$digest  $dir/cli.tar.gz" | shasum -a 256 -c -
fi
tar -xzf "$dir/cli.tar.gz" -C "$dir" "$name/wasm-bindgen"
bin="${CARGO_HOME:-$HOME/.cargo}/bin"
mkdir -p "$bin"
install -m 755 "$dir/$name/wasm-bindgen" "$bin/wasm-bindgen"
