FROM base AS installer

# copy all source files and prune to app dependencies
COPY packages ./packages
COPY apps/api ./apps/api
RUN turbo prune @bubsie/api --docker

FROM base AS builder

# install dependencies solo
COPY --from=installer /app/out/json/ .
RUN LEFTHOOK=0 pnpm install --frozen-lockfile

# copy source from pruned output and then build
COPY --from=installer /app/out/full/ .
RUN --mount=type=secret,id=TURBO_TOKEN,env=TURBO_TOKEN \
    --mount=type=secret,id=TURBO_TEAM,env=TURBO_TEAM \
    --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store \
    pnpm turbo build --filter=@bubsie/api

# Drizzle can generate owner-only directories. The non-root service must be
# able to discover every migration, including those from a local checkout.
RUN chmod -R a+rX packages/db/src/migrations

FROM runner

COPY --from=binwiederhier/ntfy:v2.41.0@sha256:08ef0c00ff7d0d6b2bbd706944fdd3e0da30f317905426ffbc76c3d73d33cb90 /usr/bin/ntfy /usr/local/bin/ntfy
COPY apps/api/start.sh /usr/local/bin/bubsie-start
ENV BUBSIE_TIMER_RELAY=1

RUN addgroup --system --gid 1001 nodejs && \
    adduser --system --uid 1001 appuser
USER appuser

COPY --from=builder /app .

ENV PORT=4000
EXPOSE 4000

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -sf http://localhost:${PORT}/readyz | jq -e '.status == "ok"' > /dev/null

CMD [ "dumb-init", "sh", "/usr/local/bin/bubsie-start" ]
