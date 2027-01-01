#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
cd api
node --input-type=module --eval '
import { randomUUID, randomBytes } from "node:crypto";
import { seal } from "./src/timers/envelope.ts";
const key = randomBytes(32).toString("base64");
const id = randomUUID();
const sealed = seal(key, { id, kind: "sleep", start: 1800000000 });
process.stdout.write(JSON.stringify({key,id,sealed}));
' > "$scratch/timer.json"
cd ../rune/ios
xcrun swiftc TimerEnvelope.swift tests/TimerEnvelopeTests.swift -o "$scratch/test"
"$scratch/test" "$scratch/timer.json"
