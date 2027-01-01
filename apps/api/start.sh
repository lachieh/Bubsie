#!/bin/sh
set -eu
# dumb-init signals the whole process group. A relay restart must not take
# down the journal API. All published messages are encrypted sync hints.
if [ "${BUBSIE_TIMER_RELAY:-}" = 1 ] && [ "${BUBSIE_API_TIMER_PUSH_ENABLED:-true}" != false ]; then
  (
    while true; do
      env -i /usr/local/bin/ntfy serve --listen-http 127.0.0.1:8091 \
        --cache-duration 15m --attachment-expiry-duration 15m --web-root disable --log-level warn \
        --visitor-subscription-limit 1000 --visitor-request-limit-burst 1000 \
        --visitor-request-limit-replenish 100ms || echo "Timer relay stopped" >&2
      sleep 5
    done
  ) &
fi
exec node apps/api/dist/index.js
