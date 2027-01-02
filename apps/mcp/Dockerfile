FROM base AS installer

# copy all source files and prune to app dependencies
COPY packages ./packages
COPY apps/mcp ./apps/mcp
RUN turbo prune @bubsie/mcp --docker

FROM base AS builder

# install dependencies solo
COPY --from=installer /app/out/json/ .
RUN LEFTHOOK=0 pnpm install --frozen-lockfile

# copy source from pruned output and then build
COPY --from=installer /app/out/full/ .
RUN --mount=type=secret,id=TURBO_TOKEN,env=TURBO_TOKEN \
    --mount=type=secret,id=TURBO_TEAM,env=TURBO_TEAM \
    --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store \
    pnpm turbo build --filter=@bubsie/mcp

FROM runner

RUN addgroup --system --gid 1001 nodejs && \
    adduser --system --uid 1001 appuser
USER appuser

COPY --from=builder /app .

ENV BUBSIE_MCP_MODE=http
ENV BUBSIE_MCP_LISTEN_HOST=0.0.0.0
ENV BUBSIE_MCP_PORT=8262
EXPOSE 8262

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -sf http://localhost:${BUBSIE_MCP_PORT}/readyz | jq -e '.status == "ok"' > /dev/null

CMD [ "dumb-init", "node", "apps/mcp/dist/index.js" ]
