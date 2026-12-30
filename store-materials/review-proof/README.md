# Local Bubsie review rehearsal

This is an isolated test fixture. It provides no public sign-in endpoint and does not change Bubsie’s sign-in screen, API schema or production configuration. Nothing here is a store credential or a live reviewer address.

Run from the repository root with the workspace dependencies installed, Node 24, a local Docker engine and a cached `postgres:17` image.

```sh
bash apps/rune/target/Bubsie-review-proof/run.sh
```

[The runner](run.sh) type-checks a temporary copy of the API with [the fixture](review.ts) and [its tests](review.test.ts). It opens a random loopback port for its own PostgreSQL container, generates temporary credentials, starts with an empty in-memory database and removes the container and temporary files at exit. It never pulls an image. The ignored proof directory stays in place. Keep it alongside the submission draft.

## Verified locally on December 30, 2026

All seven cases passed on the current working copy at `a3b9610d34d2` plus the uncommitted sign-in changes. The tests use the existing GraphQL API, the app’s own [Rune operations](../../src/operations.rs), PostgreSQL 17 and the actual API migration path. The review service and inbox are in-process fixtures. Nodemailer delivers only to test memory. No hosted system receives requests or email.

| Scenario | Observed result |
| --- | --- |
| Existing email during upgrade | The database received an unconsumed old-format link before the email migration. API startup applied the migration. The pending link redeemed exactly once. |
| Installation and login selection | The fixture accepted only its exact HTTPS origin and its own credentials. An unrelated server, the production address, a different port, cleartext HTTP and credentials mixed between stores were refused. |
| Simultaneous login | Two logins for the same store produced one household. The second store received a different family. Each saw 21 fictional care entries spanning seven days and three measurements. Sign-in sent no mail. |
| Deletion and fresh login, once per store | A second session saw the new entry. The real deletion mutation required a separate eight-digit confirmation. Both old sessions lost access and could no longer refresh. Two new logins created just one fresh family with different IDs. The new mailbox was empty. The other family stayed available. |
| Invitations, once per store | A second fictional caregiver received an invitation in that store’s private inbox. Redeeming the invitation and joining showed the same care entries. Deleting the second caregiver preserved the original family. The other store’s inbox stayed empty. |

TypeScript, Oxlint, Oxfmt and ShellCheck also passed. The runner executes TypeScript and Vitest. The other checks were run separately on these files.

## Scope for a real installation

The fixture assumes one process, a disposable database, test-only credentials and no public network. Keep it out of the production build. It models the review identity and its current Bubsie family separately, so account deletion can revoke every old session while the same store login provisions a new family.

For a live review installation, use an independent HTTPS host, database, storage, session keys, rate-limited identity service and per-store inboxes. Isolate mail delivery at the network boundary, limit it to the review accounts and their companion addresses, and purge old mail on account deletion. Avoid accepting an arbitrary client-supplied origin as proof of identity. The signed app must restrict the demo control and credential destination to the known review installation, disable redirects, and leave ordinary sign-in unchanged. A different server must never receive demo credentials through discovery or a stale selection.

Rehearse the [private review notes](../Bubsie-store-submission-draft.md#private-review-fields) on fresh signed installs, including sign-out, a reinstall, a second caregiver, deletion, and switching back to the default server. Hosted availability, actual mail isolation, platform credential storage, network enforcement and the native demo control remain unverified.
