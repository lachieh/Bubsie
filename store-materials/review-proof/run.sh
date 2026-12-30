#!/bin/bash
# Run a local, disposable rehearsal. This runner never uses an existing database.
set -euo pipefail
umask 077
proof="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$proof/../../../.." && pwd)"
api="$root/apps/api"
migrations="$root/packages/db/src/migrations"
scratch="$(mktemp -d "${TMPDIR:-/tmp}/bubsie-review-proof.XXXXXXXX")"
container=""
cleanup() {
  if [[ -n "$container" ]]; then
    docker rm --force "$container" >/dev/null
  fi
  rm -rf -- "$scratch"
}
trap cleanup EXIT
trap 'exit 130' INT TERM

test -f "$migrations/20261230024732_email_sign_in/migration.sql"
test -x "$api/node_modules/.bin/vitest"
cp -R "$api/src" "$scratch/src"
cp "$api"/{package.json,tsconfig.json,vitest.config.ts} "$scratch/"
cp "$proof"/{review.ts,review.test.ts} "$scratch/src/"
cp "$root/apps/rune/src/operations.rs" "$scratch/"
ln -s "$api/node_modules" "$scratch/node_modules"
mkdir "$scratch/previous"
for dir in "$migrations"/*; do
  if [[ "$(basename "$dir")" < 20261230024732_email_sign_in ]]; then
    cp -R "$dir" "$scratch/previous/"
  fi
done
cd "$scratch"
node_modules/.bin/tsc --noEmit

# Bind a new, memory-backed PostgreSQL instance to a random loopback port.
# No production settings, developer .env files or mailboxes are used.
random_hex() { node -e 'process.stdout.write(require("node:crypto").randomBytes(32).toString("hex"))'; }
export POSTGRES_PASSWORD
POSTGRES_PASSWORD="$(random_hex)"
database="bubsie_review_$(random_hex | cut -c1-16)"
container="$(docker run --pull=never --rm --detach --env POSTGRES_PASSWORD \
  --env POSTGRES_DB="$database" --publish 127.0.0.1::5432 \
  --tmpfs /var/lib/postgresql/data:rw postgres:17)"
port="$(docker port "$container" 5432/tcp | sed -n 's/^127\.0\.0\.1://p')"
[[ "$port" =~ ^[0-9]+$ ]]
for attempt in {1..60}; do
  if docker exec "$container" pg_isready -q -h 127.0.0.1 -U postgres -d "$database"; then
    break
  fi
  if [[ "$attempt" == 60 ]]; then
    echo 'Temporary PostgreSQL did not become ready.' >&2
    exit 1
  fi
  sleep 0.5
done

export REVIEW_PROOF_URL="postgres://postgres:$POSTGRES_PASSWORD@127.0.0.1:$port/$database"
unset POSTGRES_PASSWORD
export MIGRATIONS_PATH="$migrations"
unset DATABASE_URL SKIP_MIGRATIONS
HOME="$scratch" XDG_CONFIG_HOME="$scratch/.config" \
  node_modules/.bin/vitest run src/review.test.ts --no-cache --reporter=verbose
