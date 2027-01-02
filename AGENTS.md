# Bubsie Monorepo — Agent Guide

## Overview

Bubsie is a pnpm monorepo with a TypeScript GraphQL API backed by PostgreSQL and
one Rust app for browsers, iOS and Android, built with Rune. A small Next.js
site serves the browser build and the public pages.
The project is in early stage — auth (magic links), user management, and basic
infrastructure are in place, with the product domain still being built out.

## Monorepo Structure

```
bubsie/
├── apps/
│   ├── api/              # GraphQL Yoga API (port 4000)
│   │   ├── src/
│   │   │   ├── auth/     # JWT + magic link logic
│   │   │   ├── email/    # Nodemailer transport (SMTP)
│   │   │   ├── schema/   # Pothos GraphQL schema
│   │   │   ├── context.ts
│   │   │   └── index.ts  # HTTP server entry point
│   │   └── Dockerfile
│   ├── rune/             # The app: browser (Wasm), iOS and Android
│   │   ├── src/
│   │   │   ├── ui/       # Screens
│   │   │   └── app/      # State, links, sync
│   │   ├── web/          # Browser bridge and service worker
│   │   ├── ios/          # Xcode project
│   │   └── android/      # Gradle project
│   └── web/              # Next.js site that serves the app (port 3000)
│       ├── public/rune/  # The app's page and compiled output
│       ├── src/app/      # Home, privacy, account deletion, health checks
│       └── Dockerfile
├── packages/
│   ├── db/               # Drizzle ORM schema, client, migrations
│   │   ├── src/
│   │   │   ├── schema/   # Table definitions (users, magic_links)
│   │   │   ├── client.ts # Database connection + Drizzle instance
│   │   │   └── index.ts  # Re-exports
│   │   └── drizzle.config.ts
│   └── tsconfig/         # Shared TypeScript configs
│       ├── base.json     # Strict TS base
│       ├── node.json     # Node.js (NodeNext modules, ES2022)
│       └── nextjs.json   # Next.js (Bundler resolution, JSX)
├── .github/workflows/
│   ├── ci.yml            # Lint → type-check → migrate → build
│   ├── cd.yml            # Changesets version/tag + Docker build → GHCR
│   ├── deploy.yml        # Roll staging or production by hand
│   └── play.yml          # Android app → Google Play
├── docker-compose.yml      # Local dev services (Postgres + Mailpit)
├── docker-compose.test.yml # Full stack from local Dockerfiles
├── docker-compose.prod.yml # Full stack from GHCR images
├── .oxlintrc.json          # Lint config (extends ultracite presets)
├── .oxfmtrc.jsonc          # Format config (oxfmt)
├── .dockerignore
├── turbo.json
└── pnpm-workspace.yaml
```

**Tooling**: Turborepo, pnpm 10.x workspaces, Ultracite (oxlint + oxfmt),
Node.js 24, TypeScript 5.

## Tech Stack

| Layer        | Technology                                        |
| ------------ | ------------------------------------------------- |
| Runtime      | Node.js 24                                        |
| Language     | TypeScript 5 (strict mode)                        |
| Package Mgr  | pnpm 10.29.3 with workspaces                      |
| Monorepo     | Turborepo                                         |
| API Server   | GraphQL Yoga 5 (standalone HTTP)                  |
| Schema       | Pothos type-safe schema builder                   |
| App          | Rust with Rune (Wasm, iOS, Android)               |
| Public pages | Next.js 16 (App Router, React 19)                 |
| Styling      | Tailwind CSS 4 (public pages only)                |
| ORM          | Drizzle ORM (beta channel: 1.0.0-beta.17)         |
| Database     | PostgreSQL 17                                     |
| Auth         | JWT (jose, HS256) + magic links                   |
| Email        | Nodemailer (Mailpit in dev)                       |
| Linting      | Ultracite 7.3.1 (oxlint + oxfmt)                  |
| CI           | GitHub Actions                                    |
| Releases     | @changesets/cli                                   |
| Docker       | Multi-stage builds, GHCR registry                 |
| Testing      | Playwright 1.56.1 (installed, not yet configured) |
| Hosting      | Self-hosted Docker images (GHCR)                  |

## Essential Commands

```sh
# Development
pnpm install              # install all dependencies
docker compose up -d      # start Postgres + Mailpit
pnpm dev                  # build the app, then start API (4000) + web (3000)
pnpm rune:web             # rebuild the app after changing apps/rune

# Code quality
pnpm check                # lint with ultracite (oxlint)
pnpm fix                  # auto-fix lint + format (oxfmt)

# Database
pnpm db:generate          # generate migration from schema changes
pnpm db:migrate           # apply pending migrations
pnpm db:studio            # open Drizzle Studio GUI

# Build
pnpm build                # build all apps

# Type checking (as CI does it)
pnpm --filter @bubsie/api exec tsc --noEmit
pnpm --filter @bubsie/web exec tsc --noEmit

# Releases
pnpm changeset            # create changeset for PR
pnpm version              # bump versions from changesets
pnpm release              # create git tags
```

## Live Types via publishConfig

Internal packages use the **publishConfig pattern** for instant type feedback
without build steps. This is critical to understand for this monorepo.

### How it works

The `exports` field points at raw `.ts` source files:

```json
"exports": {
  ".": { "default": "./src/index.ts" },
  "./schema": { "default": "./src/schema/index.ts" }
}
```

During development, `tsx`, Next.js (`transpilePackages`), and TypeScript resolve
these entries directly. No `tsc --watch` needed.

The `publishConfig` block overrides `exports` at publish time for external
consumers. **pnpm is the only package manager that supports this.**

### Rules for new internal packages

1. Set `"exports"` to point at raw `.ts` entry points.
2. Add a `"publishConfig"` block mapping the same entries to compiled `dist/`
   outputs with explicit `"types"` and `"import"` conditions.
3. Do **not** add top-level `"main"` or `"types"` fields.
4. If consumed by Next.js, add to `transpilePackages` in
   `apps/web/next.config.ts`.

## Database

### Schema (`packages/db/src/schema/`)

Two tables currently defined:

**users** — `packages/db/src/schema/users.ts`

- `id` (uuid, PK, auto-generated)
- `email` (text, unique, not null)
- `name` (text, nullable)
- `createdAt` / `updatedAt` (timestamptz)

**magic_links** — `packages/db/src/schema/magic-links.ts`

- `id` (uuid, PK, auto-generated)
- `email` (text, not null)
- `token` (text, unique, not null)
- `expiresAt` (timestamptz, not null)
- `usedAt` (timestamptz, nullable — marks token as consumed)
- `createdAt` (timestamptz)

### Client (`packages/db/src/client.ts`)

Uses `drizzle-orm/postgres-js` with the `postgres` driver. Requires
`DATABASE_URL` env var. Exports `db` instance and `Database` type.

### Drizzle Config

- Dialect: `postgresql`
- Schema: `./src/schema/index.ts`
- Migrations output: `./src/migrations`

### Workflow

After editing a schema file:

1. `pnpm db:generate` — generates SQL migration
2. `pnpm db:migrate` — applies it to the database

### Conventions

- Column names: `snake_case` in SQL, `camelCase` in TypeScript
- All tables use `uuid` primary keys with `defaultRandom()`
- Timestamps use `timestamp("name", { withTimezone: true })`
- Schema columns are ordered alphabetically in the Drizzle definition

## GraphQL API (`apps/api`)

### Server Setup (`apps/api/src/index.ts`)

Standalone HTTP server using `createYoga` from `graphql-yoga`. CORS configured
to accept requests from `WEB_URL` (defaults to `http://localhost:3000`).

### Context (`apps/api/src/context.ts`)

Every request creates a context with:

- `db` — Drizzle database instance
- `currentUser` — JWT payload (`{ sub, email }`) or `null` if unauthenticated

Authentication is extracted from the `Authorization: Bearer <token>` header.

### Schema (Pothos) — `apps/api/src/schema/`

| File           | Purpose                                        |
| -------------- | ---------------------------------------------- |
| `builder.ts`   | SchemaBuilder instance, typed with Context     |
| `types.ts`     | Object types: `User`, `AuthPayload`            |
| `queries.ts`   | Query fields: `me`                             |
| `mutations.ts` | Mutation fields: email sign-in by link or code |
| `index.ts`     | Imports all files, exports built `schema`      |

**Adding new types/queries/mutations**: Create or edit files in
`apps/api/src/schema/`, then import them in `index.ts`. Pothos registers
types and fields on the builder as a **side effect** of importing the module.
The import in `index.ts` is what makes them part of the schema — if you forget
the import, the type/field won't exist. Use `builder.queryField()`,
`builder.mutationField()`, `builder.objectRef()`, etc.

### Auth Module (`apps/api/src/auth/`)

**jwt.ts** — Token signing (HS256, 7-day expiry) and verification using `jose`.
Secret from `JWT_SECRET` env var.

**magic-link.ts** — Email sign-in:

- `requestEmailSignIn(email, native)` — emails a link and a six-digit code
- `verifySignInCode(requestId, code)` — redeems the code, five guesses at most
- `requestMagicLink(email)` — link only, for apps from before codes
- `verifyMagicLink(token)` — validates, marks used, upserts user, returns JWT

The link and the code share one row, so either works once within 15 minutes.
The database keeps only their digests.

### Email (`apps/api/src/email/send.ts`)

Nodemailer transport configured via `SMTP_HOST`/`SMTP_PORT` env vars. In dev,
points to Mailpit (localhost:1025). Sends HTML + plaintext magic link emails.

## App (`apps/rune`)

Every screen lives here, for browsers and phones alike. Read
[its README](apps/rune/README.md) before changing it. State and sync rules are
in `src/app`, screens in `src/ui`, and unsent changes in `src/journal.rs`.
`web/platform.js` supplies browser services such as storage and passkeys.

The browser build is one static page, `apps/web/public/rune/index.html`.
`next.config.ts` returns it for every address in
`apps/web/src/lib/app-routes.json`, and the worker at `/sw.js` answers the same
addresses offline. `src/app/links.rs` decides which screen an address opens.
`pnpm rune:web` generates `public/rune/pkg` and `public/sw.js`. Neither is
committed.

Hand over an Android test build as a download link the human's phone can open
over Wi-Fi or Tailscale, served from the machine that built it. Fetch it from
the LAN or Tailscale address, not localhost, before sending it, and keep the
server running until the human has installed it. A file path on the Mac is not
a handoff.

## Public Site (`apps/web`)

Next.js App Router with Tailwind CSS 4 (PostCSS plugin). It has no app screens.

| File                              | Purpose                                    |
| --------------------------------- | ------------------------------------------ |
| `src/app/page.tsx`                | Home page. Opens the app if signed in      |
| `src/app/privacy/page.tsx`        | Privacy policy                             |
| `src/app/account/delete/page.tsx` | Account deletion without the app           |
| `src/app/.well-known/`            | Runtime config and native app associations |
| `src/app/rune/confirm-device/`    | Lets a station move to another server      |
| `src/app/globals.css`             | Theme colors, also read by the app         |
| `public/rune/account-storage.js`  | Browser records shared with the app        |

## Auth Flow (End-to-End)

1. User visits `/auth/login`, enters email
2. The app sends the `requestEmailSignIn(email, native)` mutation
3. API stores digests of a token and a code in `magic_links` and emails both
4. User opens the link (`/auth/verify#token=<uuid>` for the phone apps,
   `/auth/verify/web#token=<uuid>` for browsers) or types the six-digit code
5. The app removes the token from its address and calls
   `verifyMagicLink(token)`, or calls `verifySignInCode(requestId, code)`
6. API validates it (not expired, not used), marks as used, upserts user
7. API returns a 15-minute JWT and a 30-day refresh token
8. The app stores both: `localStorage` in a browser, the system credential store
   on phones
9. Subsequent requests include `Authorization: Bearer <token>` header

## TypeScript Configuration

Three shared configs in `packages/tsconfig/`:

- **base.json** — Strict mode, ES2022 target, declaration maps, `skipLibCheck`
- **node.json** — Extends base. `NodeNext` module resolution, `outDir: ./dist`
- **nextjs.json** — Extends base. `Bundler` resolution, JSX preserve, `noEmit`,
  Next.js plugin

All configs use `"isolatedModules": true` for compatibility with transpilers.

## CI/CD

### CI Pipeline (`.github/workflows/ci.yml`)

Runs on PRs, pushes to main, and manual dispatch:

1. Start Postgres 17 service container
2. `pnpm install --frozen-lockfile`
3. `pnpm check` (lint)
4. `tsc --noEmit` for API and web (type-check)
5. `pnpm db:generate` + `pnpm db:migrate`
6. `pnpm build`

### Image Pipeline (`.github/workflows/cd.yml`)

On every push to main, `changesets/action` either opens a "Version Packages"
PR or, when that PR merges, tags the released apps (`@bubsie/api@x.y.z`).

- **Every main commit**: Detects affected apps via `turbo --affected`, builds
  only changed Docker images, tags `nightly` + `sha-<hash>`.
- **Releases**: Apps tagged in the same run are also tagged with their version
  and `latest`. This happens in the same run because tags pushed with
  `GITHUB_TOKEN` don't trigger workflows.

The API and MCP images get a smoke test before the job finishes. The
workflow only builds and pushes images. A cleanup job prunes untagged
versions, keeping 10 per package.

### Hosted Deployments (`.github/workflows/deploy.yml`)

The hosted servers don't pull new images by themselves. After CD finishes, run
the **Deploy** workflow from `main` for `staging` (`nightly`) or `production`
(`latest`). It stops unless CD succeeded for that commit. It rolls the API,
waits for its migrations and `/readyz`, rolls the web app, then checks the
public pages. In environments with `COOLIFY_UUID_MCP`, it deploys MCP
between the API and web app. The server shares the web origin and reports
its own health at `/mcp/readyz`. See [MCP hosting](apps/mcp/README.md).
Each GitHub environment holds its application IDs as
variables and its addresses as secrets, because this repository's logs are
public.
Self-hosted servers don't use this workflow.

Deploying `production` then deploys `review`, the server that app store reviewers
use. See [its setup](apps/rune/STORE-LAUNCH.md#review-access).

### Google Play (`.github/workflows/play.yml`)

A production deployment builds the newest `@bubsie/web` tag and puts it
on Play's internal track by default. For server-only changes set
`publish_play` to false. Changes to `apps/rune` need a `@bubsie/web` changeset,
or they never reach that tag. Promotion to production is a manual run. See
[the release steps](apps/rune/README.md#google-play).

Images published to GHCR:

- `ghcr.io/<owner>/bubsie-api`
- `ghcr.io/<owner>/bubsie-web`
- `ghcr.io/<owner>/bubsie-mcp`

### Changesets

```sh
pnpm changeset     # add changeset before merging PR
```

The release workflow handles `version` and `release` automatically.

Changesets config (`.changeset/config.json`): access `restricted` (private
packages), base branch `main`, internal dependency updates use `patch`.

## Docker

### API Dockerfile (`apps/api/Dockerfile`)

4-stage build: base → deps → build → runner.

- Uses `pnpm deploy --prod` with hoisted node-linker for minimal production image
- Health check: GraphQL introspection query on port 4000
- Runs as non-root `appuser`

### Web Dockerfile (`apps/web/Dockerfile`)

Builds the app to WebAssembly in a Rust stage, and the Next.js site in others.

- Uses Next.js `output: "standalone"` for minimal image
- Copies standalone server + static assets
- Runs as non-root `nextjs` user

### Docker Compose Variants

Three compose files for different environments:

**`docker-compose.yml`** — Local dev (services only, apps run via `pnpm dev`):

```sh
docker compose up -d
```

- **PostgreSQL 17** — `localhost:5432` (user/pass/db: `bubsie`)
- **Mailpit** — SMTP on `localhost:1025`, web UI on `localhost:8025`

**`docker-compose.test.yml`** — Full stack from local Dockerfiles:

- Builds API + Web images from source
- Postgres with health check, API depends on healthy Postgres
- Web depends on API. Mailpit included.

**`docker-compose.selfhost.yml`** — Full stack from GHCR images, for running
your own instance. Reads required settings from `.env`; see the README's
Self-hosting section.

## Configuration

### Mobile signing

For operator access, use the [mobile signing setup](README.md#mobile-signing-access).
Only a human runs the initial 1Password setup in their terminal. Check that
`OP_SERVICE_ACCOUNT_TOKEN` is nonempty inside `mise x` before calling
`fnox exec -- op`. Without the token, the CLI can prompt the desktop user.
`agent-bubsie` should see only `project-bubsie` (read/write) and
`Agent Automation` (read-only). Use `fnox get` for individual signing
values and keep them out of output, command arguments and the repository.

### Application settings

Apps use `@bubsie/standard-config`. Each setting can come from an environment
variable (`BUBSIE_API_*`, `BUBSIE_WEB_*`) or a YAML file in `.config/`
(`bubsie_api.local.yaml`, `bubsie_web.local.yaml`, gitignored). Copy the
`.config/*.example.yaml` files to get started.

Anything that names a URL or domain has no default: the API and web servers
exit at startup if it is missing. The web app serves its public settings at
`/.well-known/config` at runtime, so images contain no environment-specific
values.

### API (`BUBSIE_API_*`)

| Variable                  | Required | Purpose                                        |
| ------------------------- | -------- | ---------------------------------------------- |
| `BUBSIE_API_DATABASE_URL` | yes      | Postgres connection                            |
| `BUBSIE_API_JWT_SECRET`   | yes      | HS256 signing key (16+ chars)                  |
| `BUBSIE_API_WEB_URL`      | yes      | Public web URL (CORS, passkeys, email links)   |
| `BUBSIE_API_SMTP_HOST`    | yes      | Mail server host                               |
| `BUBSIE_API_SMTP_FROM`    | yes      | Sender address                                 |
| `BUBSIE_API_SMTP_PORT`    | no       | Mail server port (default `1025`)              |
| `BUBSIE_API_SMTP_USER`    | no       | SMTP username                                  |
| `BUBSIE_API_SMTP_PASS`    | no       | SMTP password                                  |
| `BUBSIE_API_RP_NAME`      | no       | Name shown in passkey prompts (default Bubsie) |
| `BUBSIE_API_PORT`         | no       | API server port (default `4000`)               |

### Web (`BUBSIE_WEB_*`)

| Variable             | Required | Purpose                 |
| -------------------- | -------- | ----------------------- |
| `BUBSIE_WEB_API_URL` | yes      | Public GraphQL endpoint |

### `packages/db/.env`

| Variable       | Purpose                        |
| -------------- | ------------------------------ |
| `DATABASE_URL` | Drizzle CLI (generate/migrate) |

## Code Conventions

### Style & Formatting

- **Ultracite** handles all formatting and linting. Run `pnpm fix` before
  committing.
- **oxfmt** for formatting (`.oxfmtrc.jsonc`): 80-char width, double quotes,
  semicolons, 2-space indent, trailing commas (ES5), sorted imports
  (ascending, case-insensitive), sorted `package.json` fields.
- **oxlint** for linting (`.oxlintrc.json`): extends ultracite core + next +
  react presets. `oxc/no-barrel-file` is explicitly disabled (barrel files
  are allowed).
- No pre-commit hooks (no husky/lint-staged).

### TypeScript Patterns

- ESM throughout (`"type": "module"` in all packages)
- `.js` extensions in relative imports (required for NodeNext resolution):
  `import { foo } from "./bar.js"`
- Arrow functions for exports and callbacks
- `const` by default, `let` only when needed
- Destructuring for object parameters
- `unknown` over `any`
- Alphabetical ordering of object properties in schema definitions

### GraphQL Patterns

- Pothos builder pattern: one file per concern (types, queries, mutations)
- `builder.queryField()` / `builder.mutationField()` for individual fields
- `objectRef<Shape>("TypeName")` for type definitions
- All query/mutation files must be imported in `schema/index.ts`

### Database Patterns

- Drizzle `pgTable()` definitions with `snake_case` SQL names
- TypeScript column properties in `camelCase`
- UUID primary keys everywhere
- All timestamps include timezone (`withTimezone: true`)
- Alphabetical column ordering in table definitions

### Frontend Patterns

- App screens and behavior go in `apps/rune`, never in `apps/web`
- Public pages use `"use client"` only where needed and Tailwind classes in JSX
- Link to the app with `<a>`, not `next/link`. It is a separate document
- Path alias: `@/*` maps to `./src/*` in `apps/web/tsconfig.json`

### Import Style

- External packages first, then internal packages, then relative imports
- Explicit `.js` extension on all relative imports in Node packages

## Testing

No automated test suite yet. Playwright 1.56.1 is installed as a root
devDependency but has no config file or test files. Quality assurance is
currently handled by:

- **Static analysis**: Ultracite (oxlint) catches common issues
- **Type checking**: `tsc --noEmit` in CI for both apps
- **Docker smoke tests**: API image health check in the CD workflow
- **Integration testing**: `docker-compose.test.yml` provides a full-stack
  environment for manual or future automated testing

## Quick Start for New Developers

```sh
git clone <repo-url> && cd bubsie
pnpm install
cp .config/bubsie_api.example.yaml .config/bubsie_api.local.yaml
cp .config/bubsie_web.example.yaml .config/bubsie_web.local.yaml
cp packages/db/.env.example packages/db/.env
docker compose up -d
pnpm db:generate
pnpm db:migrate
pnpm dev
```

- API playground: http://localhost:4000/graphql
- Web app: http://localhost:3000
- Mailpit UI: http://localhost:8025

# Ultracite Code Standards

This project uses **Ultracite**, a zero-config preset that enforces strict code quality standards through automated formatting and linting.

## Quick Reference

- **Format code**: `pnpm ultracite fix`
- **Check for issues**: `pnpm ultracite check`
- **Diagnose setup**: `pnpm ultracite doctor`

Oxlint + Oxfmt (the underlying engine) provides robust linting and formatting. Most issues are automatically fixable.

---

## Core Principles

Write code that is **accessible, performant, type-safe, and maintainable**. Focus on clarity and explicit intent over brevity.

### Type Safety & Explicitness

- Use explicit types for function parameters and return values when they enhance clarity
- Prefer `unknown` over `any` when the type is genuinely unknown
- Use const assertions (`as const`) for immutable values and literal types
- Leverage TypeScript's type narrowing instead of type assertions
- Use meaningful variable names instead of magic numbers - extract constants with descriptive names

### Modern JavaScript/TypeScript

- Use arrow functions for callbacks and short functions
- Prefer `for...of` loops over `.forEach()` and indexed `for` loops
- Use optional chaining (`?.`) and nullish coalescing (`??`) for safer property access
- Prefer template literals over string concatenation
- Use destructuring for object and array assignments
- Use `const` by default, `let` only when reassignment is needed, never `var`

### Async & Promises

- Always `await` promises in async functions - don't forget to use the return value
- Use `async/await` syntax instead of promise chains for better readability
- Handle errors appropriately in async code with try-catch blocks
- Don't use async functions as Promise executors

### React & JSX

- Use function components over class components
- Call hooks at the top level only, never conditionally
- Specify all dependencies in hook dependency arrays correctly
- Use the `key` prop for elements in iterables (prefer unique IDs over array indices)
- Nest children between opening and closing tags instead of passing as props
- Don't define components inside other components
- Use semantic HTML and ARIA attributes for accessibility:
  - Provide meaningful alt text for images
  - Use proper heading hierarchy
  - Add labels for form inputs
  - Include keyboard event handlers alongside mouse events
  - Use semantic elements (`<button>`, `<nav>`, etc.) instead of divs with roles

### Error Handling & Debugging

- Remove `console.log`, `debugger`, and `alert` statements from production code
- Throw `Error` objects with descriptive messages, not strings or other values
- Use `try-catch` blocks meaningfully - don't catch errors just to rethrow them
- Prefer early returns over nested conditionals for error cases

### Code Organization

- Keep functions focused and under reasonable cognitive complexity limits
- Extract complex conditions into well-named boolean variables
- Use early returns to reduce nesting
- Prefer simple conditionals over nested ternary operators
- Group related code together and separate concerns

### Security

- Add `rel="noopener"` when using `target="_blank"` on links
- Avoid `dangerouslySetInnerHTML` unless absolutely necessary
- Don't use `eval()` or assign directly to `document.cookie`
- Validate and sanitize user input

### Performance

- Avoid spread syntax in accumulators within loops
- Use top-level regex literals instead of creating them in loops
- Prefer specific imports over namespace imports
- Avoid barrel files (index files that re-export everything)
- Use proper image components (e.g., Next.js `<Image>`) over `<img>` tags

### Framework-Specific Guidance

**Next.js:**

- Use Next.js `<Image>` component for images
- Use `next/head` or App Router metadata API for head elements
- Use Server Components for async data fetching instead of async Client Components

**React 19+:**

- Use ref as a prop instead of `React.forwardRef`

**Solid/Svelte/Vue/Qwik:**

- Use `class` and `for` attributes (not `className` or `htmlFor`)

---

## Testing

- Write assertions inside `it()` or `test()` blocks
- Avoid done callbacks in async tests - use async/await instead
- Don't use `.only` or `.skip` in committed code
- Keep test suites reasonably flat - avoid excessive `describe` nesting

## When Oxlint + Oxfmt Can't Help

Oxlint + Oxfmt's linter will catch most issues automatically. Focus your attention on:

1. **Business logic correctness** - Oxlint + Oxfmt can't validate your algorithms
2. **Meaningful naming** - Use descriptive names for functions, variables, and types
3. **Architecture decisions** - Component structure, data flow, and API design
4. **Edge cases** - Handle boundary conditions and error states
5. **User experience** - Accessibility, performance, and usability considerations
6. **Documentation** - Add comments for complex logic, but prefer self-documenting code

---

Most formatting and common issues are automatically fixed by Oxlint + Oxfmt. Run `pnpm dlx ultracite fix` before committing to ensure compliance.
