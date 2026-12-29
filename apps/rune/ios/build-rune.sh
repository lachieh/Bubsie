#!/bin/bash
set -euo pipefail

cd "$SRCROOT/.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export BUBSIE_MOBILE_WEB_URL="${BUBSIE_MOBILE_WEB_URL:-https://$BUBSIE_WEB_HOST}"

profile=debug
options=(--locked --lib --crate-type staticlib)
if [[ "$CONFIGURATION" == Release ]]; then
  profile=release
  options+=(--release)
  # Keep line tables until Xcode extracts them into the archive's dSYM.
  export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
  export CARGO_PROFILE_RELEASE_STRIP=none
fi

libraries=()
for arch in $ARCHS; do
  case "$PLATFORM_NAME:$arch" in
    iphoneos:arm64) target=aarch64-apple-ios ;;
    iphonesimulator:arm64) target=aarch64-apple-ios-sim ;;
    iphonesimulator:x86_64) target=x86_64-apple-ios ;;
    *) echo "error: Unsupported iOS architecture $PLATFORM_NAME $arch" >&2; exit 1 ;;
  esac
  cargo rustc --target "$target" "${options[@]}"
  libraries+=("$CARGO_TARGET_DIR/$target/$profile/libbubsie.a")
done

if [[ ${#libraries[@]} -eq 1 ]]; then
  cp "${libraries[0]}" "$SCRIPT_OUTPUT_FILE_0"
else
  xcrun lipo -create "${libraries[@]}" -output "$SCRIPT_OUTPUT_FILE_0"
fi
