#!/bin/sh
set -eu

cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
sdk=$(xcrun --sdk macosx --show-sdk-path)
xcrun --sdk macosx swiftc -target "$(uname -m)-apple-ios16.0-macabi" \
  -F "$sdk/System/iOSSupport/System/Library/Frameworks" \
  Actions.swift Reminders.swift tests/QuickLogTests.swift tests/ReminderTests.swift -o "$work/quick-log-tests"
"$work/quick-log-tests"
