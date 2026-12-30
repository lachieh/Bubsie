#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/../.."
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
TZ=America/New_York BUBSIE_HOME_TEST_SNAPSHOT="$scratch/day.json" \
  cargo test --locked --lib app::home_widgets::ios
xcrun swiftc ios/HomeSnapshot.swift ios/tests/HomeSnapshotTests.swift -o "$scratch/check-home"
"$scratch/check-home" "$scratch/day.json"
