# Kvittert

Accounts for a parents' council (FAU): what comes in and goes out, by account, category and activity, with the
receipts, and the accounts of each year.

- **Server** (`server/`): Rust, Axum and SQLx. Serves the API and the built UI.
- **Sign-in** (`sign-in/`): a crate of its own, to be shared with Årshjul and arkitektur: OpenID Connect at the
  organization's provider, Google or Microsoft, or OAuth at GitHub.
- **UI** (`ui/`): Vue 3, TypeScript and Vite, with the look of Årshjul.
- **PostgreSQL** holds everything. The server applies its migrations as it starts.

[docs/design.md](docs/design.md) tells how it works, and what is to come. So far, the treasurer can record outlays
and pay them back, record what else comes in and goes out, match it with a file from the bank, and print the
accounts of a year.

## Try it

```sh
docker compose up -d --wait --build
docker compose run --rm demo
```

Then open <http://ledger.localhost:8390>, and sign in with the password `password` as

- `ingrid.solberg@fau.example`, who made the organization, and is an administrator
- `henrik.aasen@fau.example`, the treasurer
- `jonas.strand@fau.example`, the auditor, who can only look
- `nora.bakken@fau.example`, whom nobody has invited

Without the demo, Ingrid makes the organization as she signs in. `docker compose down --volumes` removes it all.

## On a server

[deploy/server](deploy/server/README.md) runs it on one server with Docker, with HTTPS and nightly backups, and tells
how to install, update and restore it, also with the image in a private registry that the server updates itself
from.

## Configuration

Secrets can be in files instead: `LEDGER_DATABASE_URL_FILE` names one that has `LEDGER_DATABASE_URL`, and so on.

| Variable                          |                                                                             |
| --------------------------------- | --------------------------------------------------------------------------- |
| `LEDGER_PUBLIC_URL`               | Required. Where browsers reach it, such as `https://regnskap.example.org`   |
| `LEDGER_DATABASE_URL`             | Required. `postgres://user:password@host/database`                          |
| `LEDGER_OPERATOR_EMAILS`          | Required. Who may make and rename organizations, between commas             |
| `LEDGER_GOOGLE_CLIENT_ID`         | With `LEDGER_GOOGLE_CLIENT_SECRET`, sign-in with Google                     |
| `LEDGER_MICROSOFT_CLIENT_ID`      | With `LEDGER_MICROSOFT_CLIENT_SECRET`, sign-in with Microsoft               |
| `LEDGER_GITHUB_CLIENT_ID`         | With `LEDGER_GITHUB_CLIENT_SECRET`, sign-in with GitHub                     |
| `LEDGER_OIDC_ISSUER`              | With `LEDGER_OIDC_CLIENT_ID` and `_CLIENT_SECRET`, sign-in at that provider |
| `LEDGER_OIDC_INTERNAL_URL`        | Where the server itself reaches that provider, if not at its issuer's URL   |
| `LEDGER_OIDC_NAME`                | What that provider's button says                                            |
| `LEDGER_OIDC_KIND`                | `password` if its accounts are usernames and passwords, as at Dex           |
| `LEDGER_OIDC_SCOPES`              | `openid profile email` unless set                                           |
| `LEDGER_SESSION_HOURS`            | How long one stays signed in: 8 unless set, and at most 168                 |
| `LEDGER_DATABASE_MAX_CONNECTIONS` | 16 unless set                                                               |
| `LEDGER_LISTEN`, `LEDGER_UI_DIR`  | Set in the image                                                            |

At least one provider is needed. The redirect URI to register with each is `<LEDGER_PUBLIC_URL>/auth/callback`.

An email in `LEDGER_OPERATOR_EMAILS` counts as its provider vouches for it: of Google only for `gmail.com` and
the domain of the account's own Workspace, and of Microsoft only for its own domains, such as `outlook.com`, and
work accounts with the claim `xms_edov`. With the provider's name before it, as `google:you@gmail.com`, it counts
through that provider alone. An invitation works with any account.

`/healthz` answers while the server runs, and `/readyz` while it also reaches the database.

## Development

`scripts/check` runs everything: format, lints, types, dependencies, and unit, integration and end-to-end tests,
and `scripts/server-test`, which deploys to a throwaway server. It needs Docker, Rust with `cargo-deny`, and
Node.js 22.18 or later. `KEEP=1` leaves its stack running.

To work on the UI with changes shown at once, have the server send sign-ins back to Vite:

```sh
LEDGER_PUBLIC_URL=http://localhost:5190 docker compose up -d --wait --build
LEDGER_PUBLIC_URL=http://localhost:5190 docker compose run --rm demo
cd ui && npm ci && npm run dev
```
