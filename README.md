# Braintrust

Self-hosted, single-user multi-model chat. By default every prompt runs through a behind-the-scenes **Swarm**: a planning model chooses **Direct**, **Collaborate**, or **Compete**, frontier models contribute, a synthesis model writes the final answer, and the UI shows a clean final answer with a collapsible **Swarm Trace**. The chat composer can also target one enrolled roster model for a traditional single-model conversation.

The deployment is single-user for now. There is no in-app login wall; protect the host with Cloudflare Access. Rows still carry a `user_id` so multi-user can land later. Credentials are encrypted at rest. The backing store is **YugabyteDB YSQL**.

## Stack

| Piece | Choice |
| --- | --- |
| Shared types + swarm engine | `crates/braintrust-core` |
| API server | Rust Loco (`server/`) |
| Web + Android UI | Dioxus 0.7 (`ui/`) |
| Database | YugabyteDB YSQL via SeaORM Postgres |

## Quick start (Docker)

```bash
export BRAINTRUST_MASTER_KEY="$(openssl rand -hex 32)"
make docker
```

Then open `http://localhost:5150`.

Yugabyte YSQL listens on port **5433**. The server reads `DATABASE_URL` (default in Compose: `postgres://yugabyte:yugabyte@yugabyte:5433/yugabyte`).

## Local development

Requirements: Rust stable (1.94+), Dioxus CLI 0.7.10 (`cargo install dioxus-cli --version 0.7.10 --locked`), and either Yugabyte or PostgreSQL.

```bash
# Postgres is fine for local API work; production/self-host uses Yugabyte.
createdb braintrust_development || true
export DATABASE_URL=postgres://loco:loco@127.0.0.1:5432/braintrust_development
export BRAINTRUST_MASTER_KEY=dev-only-change-me
export LOCO_ENV=development

make server          # Loco on :5150
cd ui && dx serve --platform web
```

If `BRAINTRUST_MASTER_KEY` is unset outside production, the server logs a warning and uses a development fallback key. Set a real key before storing API keys or OAuth tokens.

Set `BRAINTRUST_MOCK_PROVIDERS=1` to exercise the swarm without live model credentials.

## Make targets

| Target | What it does |
| --- | --- |
| `make server` | Start the Loco API |
| `make web` | Release-build the Dioxus web UI into `target/dx/...` |
| `make android` | Bundle the Android APK (`dx bundle --platform android --release`) |
| `make docker` | `docker compose up --build` with Yugabyte + server |
| `make test` | `cargo test` for core + server |

## Configuration screen

- **Subscriptions**: OpenAI “Sign in with ChatGPT” (OAuth 2.0 / OIDC PKCE, loopback `http://127.0.0.1:1455/auth/callback`, paste-callback fallback) and xAI SuperGrok / X Premium+ (RFC 8628 device code against `https://auth.x.ai`). The xAI client ID is configurable and defaults to the public Grok CLI client ID, marked experimental.
- **API keys**: any number of named keys for OpenRouter, OpenAI, xAI, Anthropic, or a custom OpenAI-compatible base URL. Keys can be tested, enabled, disabled, edited, and deleted.
- **Swarm settings**: planning model, synthesis / summary model, default mode (`auto` / `collaborate` / `compete`), and the active roster (including optional OpenRouter slugs).

Direct subscription or API-key credentials are preferred; otherwise calls route through OpenRouter, mapping bare roster ids such as `grok-4` to slugs such as `x-ai/grok-4`.

## Android build

The Android target compiles the same Dioxus UI into a native APK with a WebView.

1. Install Android Studio or the command-line SDK + NDK.
2. Set `ANDROID_HOME` and `ANDROID_NDK_HOME`.
3. Install Rust Android targets:

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
cargo install dioxus-cli --version 0.7.10 --locked
```

4. Build:

```bash
make android
# or: cd ui && dx bundle --platform android --release
```

`ui/Dioxus.toml` declares `INTERNET`, network state, and the `braintrust://oauth` deep link. Point the Android app at your server with `BRAINTRUST_API_BASE` (emulator default: `http://10.0.2.2:5150`).

This Cloud Agent VM does not include the Android SDK/NDK, so the APK was not produced here.

## Tests

```bash
cargo check --workspace --exclude braintrust-ui
cargo test --workspace --exclude braintrust-ui
cd ui && dx build --platform web --release
```

Server request tests expect Postgres at `DATABASE_URL` (CI/local default `postgres://loco:loco@127.0.0.1:5432/braintrust_test`).

## Security notes

- Put Cloudflare Access in front of the app.
- Set `BRAINTRUST_MASTER_KEY` in every non-dev environment.
- Do not commit `.env`.
- Yugabyte migrations disable SeaORM’s per-migration transaction (`use_transaction = false`) because YSQL DDL is not transactional by default.
