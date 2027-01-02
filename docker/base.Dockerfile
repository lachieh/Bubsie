FROM node:24-slim
WORKDIR /app

RUN corepack enable pnpm
COPY turbo.json package.json pnpm-lock.yaml pnpm-workspace.yaml ./
COPY patches ./patches
RUN --mount=type=cache,id=pnpm,target=/root/.local/share/pnpm/store \
    LEFTHOOK=0 pnpm install --no-link-workspace-packages --frozen-lockfile
ENV PATH="/app/node_modules/.bin:$PATH"
