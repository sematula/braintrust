# Braintrust

Self-hosted, single-user multi-model chat. Every prompt runs through a **Swarm**; the UI shows a clean final answer with a collapsible **Swarm Trace**.

## Agent skills

Installed skillsets live under `.agents/skills/`. Read the matching `SKILL.md` before using one.

### Issue tracker

Issues live as GitHub Issues on `sematula/braintrust`. See `docs/agents/issue-tracker.md`.

### Triage labels

Canonical roles map 1:1 to `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, and `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context layout: `GLOSSARY.md` at the repo root and ADRs under `docs/adr/`. See `docs/agents/domain.md`.

### Matt Pocock engineering skills

Invoke these when the work matches:

- `/setup-matt-pocock-skills` — already run; re-run only to switch issue trackers.
- `/grill-with-docs`, `/grill-me`, `/grilling` — sharpen a plan before a large change.
- `/domain-modeling` — when a domain term is resolved or an ADR is warranted.
- `/tdd` — when building features or fixing bugs test-first.
- `/implement`, `/implement-spec` — when executing a spec or tickets.
- `/to-spec`, `/to-tickets` — when publishing work to GitHub Issues.
- `/triage` — when moving issues through triage roles.
- `/diagnosing-bugs` — when something is broken, throwing, or slow.
- `/code-review` — before committing a completed change.
- `/pr` — when writing a pull request body.
- `/research` — when a question needs primary-source investigation.
- `/improve-codebase-architecture`, `/codebase-design` — when deepening modules or placing seams.
- `/prototype` — when a design question needs a throwaway artifact.
- `/ask-matt` — when unsure which skill fits.
- `/wizard` — when a human must complete steps the agent cannot.
- `/handoff`, `/retro`, `/wait-what`, `/writing-for-agents` — session continuity, retrospectives, re-pitching, and agent-facing docs.

### UI/UX Pro Max

Invoke `.agents/skills/ui-ux-pro-max/SKILL.md` when designing, building, reviewing, or fixing interfaces: pages, components, design systems, accessibility, interaction, responsive layout, typography, color, or stack-specific UI. For a new page or system-wide visual direction, generate a design system with `python3 .agents/skills/ui-ux-pro-max/scripts/search.py "<query>" --design-system`. Companion skills in the same set (`ui-styling`, `design-system`, `design`, `brand`) apply when the task is styling, tokens, brand, or broader visual design.

## Architecture

Cargo workspace:

```
crates/braintrust-core   # domain models, DTOs, swarm trace schema, stream events
server/                  # Loco backend (Yugabyte YSQL via SeaORM Postgres)
ui/                      # Dioxus 0.7 web + Android clients
migration/               # SeaORM migrations owned by the Loco app
```

- **Backing store**: YugabyteDB YSQL (`DATABASE_URL`, default port 5433). Stay inside PostgreSQL features YSQL supports.
- **Auth posture**: single-user for now; no in-app login wall. Keep `user_id` (or equivalent) on owned rows so multi-user can land later. The owner protects the deployment with Cloudflare Access.
- **Credentials**: API keys and OAuth tokens encrypted at rest with authenticated encryption keyed from `BRAINTRUST_MASTER_KEY`.
- **Streaming**: SSE (or WebSocket) carries live swarm status and the final synthesized answer.

Use glossary terms from `GLOSSARY.md` in code, tests, and docs.

## Build targets

| Target | Command |
| --- | --- |
| Server | `make server` |
| Web UI | `make web` |
| Android | `make android` |
| Docker stack | `make docker` |
| Tests | `make test` |

Workspace checks: `cargo check --workspace --exclude braintrust-ui` and `cargo test --workspace --exclude braintrust-ui`. Build the web UI with `cd ui && dx build --platform web --release`.

## Coding conventions

- Prefer small, deep modules with a narrow public interface (`braintrust-core` owns shared types; `server` owns persistence and provider I/O; `ui` owns presentation).
- Keep swarm routing, collaboration, and competition logic unit-testable behind a provider trait with mocked providers.
- Do not log **Credentials**, **Master Key** material, or decrypted tokens.
- Match existing Rust style: `cargo fmt`, edition as declared per crate, no unused public surface.
- UI work follows the persisted design system under `design-system/` once generated, plus UI/UX Pro Max pre-delivery rules (contrast, 44px touch targets, visible focus, reduced motion).
