#!/usr/bin/env bash
# Roll one hosted application to the newest image for its tag, then wait until
# the new process is the one answering at its public address.
# Usage: deploy.sh <application-uuid> <public-origin>
set -euo pipefail

app=${1:?application uuid}
origin=${2:?public origin}
api="${COOLIFY_API_BASE_URL:?}/api/v1"
poll_seconds=${POLL_SECONDS:-10}

coolify() {
  curl --silent --show-error --fail-with-body --max-time 30 \
    --header "Authorization: Bearer ${COOLIFY_API_TOKEN:?}" \
    --header "Accept: application/json" "$@"
}

started=$(date +%s)
deployment=$(coolify --request POST "$api/deploy?uuid=$app" |
  jq --exit-status --raw-output '.deployments[0].deployment_uuid')
echo "Deployment $deployment started for $origin"

status=queued
for _ in $(seq 90); do
  # A dropped poll must not fail a deployment that is still running.
  status=$(coolify "$api/deployments/$deployment" | jq --raw-output .status) || status=unknown
  case "$status" in
    finished) break ;;
    failed | cancelled*)
      echo "::error::Deployment $deployment ended as $status"
      exit 1
      ;;
  esac
  sleep "$poll_seconds"
done
if [ "$status" != finished ]; then
  echo "::error::Deployment $deployment is still $status"
  exit 1
fi

# An older process can keep answering for a moment, so its uptime must be
# shorter than this deployment.
for _ in $(seq 30); do
  if ready=$(curl --silent --fail --max-time 10 "$origin/readyz") &&
    jq --exit-status --argjson age "$(($(date +%s) - started))" \
      '.status == "ok" and .uptime < $age' <<<"$ready" >/dev/null; then
    echo "$origin is ready: $ready"
    exit 0
  fi
  sleep "$poll_seconds"
done
echo "::error::$origin did not become ready with a new process"
exit 1
