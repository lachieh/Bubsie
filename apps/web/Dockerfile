FROM rust:1.100-slim AS rune-web
WORKDIR /app
COPY --from=base /usr/local/bin/node /usr/local/bin/node
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl git && \
    rm -rf /var/lib/apt/lists/* && rustup target add wasm32-unknown-unknown
COPY apps/rune/scripts/install-wasm-bindgen.sh ./apps/rune/scripts/
RUN sh apps/rune/scripts/install-wasm-bindgen.sh
COPY crates/offline-sync/Cargo.toml ./crates/offline-sync/
COPY crates/offline-sync/src ./crates/offline-sync/src
COPY apps/rune/Cargo.toml apps/rune/Cargo.lock ./apps/rune/
COPY apps/rune/src ./apps/rune/src
COPY apps/rune/assets ./apps/rune/assets
COPY apps/rune/web ./apps/rune/web
COPY apps/rune/scripts/web.mjs ./apps/rune/scripts/
COPY apps/web/src/app/globals.css ./apps/web/src/app/
COPY apps/web/src/components/blob-shapes.json apps/web/src/components/icon-paths.json ./apps/web/src/components/
COPY apps/web/src/lib/growth-tables.json apps/web/src/lib/privacy.json ./apps/web/src/lib/
COPY apps/web/public ./apps/web/public
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/build \
    CARGO_TARGET_DIR=/build node apps/rune/scripts/web.mjs

FROM base AS installer

# copy all source files and prune to app dependencies
COPY packages ./packages
COPY apps/web ./apps/web
RUN turbo prune @bubsie/web --docker

FROM base AS builder

# install dependencies solo
COPY --from=installer /app/out/json/ .
RUN --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store \
    LEFTHOOK=0 pnpm install --frozen-lockfile

# copy source from pruned output and then build
COPY --from=installer /app/out/full/ .
RUN --mount=type=secret,id=TURBO_TOKEN,env=TURBO_TOKEN \
    --mount=type=secret,id=TURBO_TEAM,env=TURBO_TEAM \
    --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store \
    pnpm turbo build --filter=@bubsie/web

FROM runner
RUN addgroup --system --gid 1001 nodejs && \
    adduser --system --uid 1001 nextjs
USER nextjs

COPY --from=builder /app/apps/web/.next/standalone  ./
COPY --from=builder /app/apps/web/.next/static      ./apps/web/.next/static
COPY --from=builder /app/apps/web/public            ./apps/web/public
COPY --from=rune-web /app/apps/web/public/rune/pkg ./apps/web/public/rune/pkg
COPY --from=rune-web /app/apps/web/public/rune-sw.js ./apps/web/public/rune-sw.js

ENV HOSTNAME="0.0.0.0"
ENV PORT=3000
EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -sf http://localhost:${PORT}/readyz | jq -e '.status == "ok"' > /dev/null

CMD ["dumb-init", "node", "apps/web/server.js"]
