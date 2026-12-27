# Domain Docs

How the engineering skills should consume this repo's domain documentation when exploring the codebase.

Braintrust is a single-user, self-hosted multi-model chat application. Every user prompt is routed through a behind-the-scenes swarm: an orchestrator chooses **Direct**, **Collaborate**, or **Compete**, frontier models contribute, and the client shows a clean final answer with an inspectable **Swarm Trace**.

## Before exploring, read these

- **`GLOSSARY.md`** at the repo root, or
- **`GLOSSARY-MAP.md`** at the repo root if it exists: it points at one `GLOSSARY.md` per context. Read each one relevant to the topic.
- **`docs/adr/`**: read ADRs that touch the area you're about to work in. In multi-context repos, also check `src/<context>/docs/adr/` for context-scoped decisions.

If any of these files don't exist, **proceed silently**. Don't flag their absence; don't suggest creating them upfront. The `/domain-modeling` skill (reached via `/grill-with-docs` and `/improve-codebase-architecture`) creates them lazily when terms or decisions actually get resolved.

## File structure

Single-context repo (this repo):

```
/
├── GLOSSARY.md
├── docs/adr/
│   └── 0001-....md
└── crates/   (or server/, ui/)
```

Multi-context repo (presence of `GLOSSARY-MAP.md` at the root):

```
/
├── GLOSSARY-MAP.md
├── docs/adr/                          ← system-wide decisions
└── src/
    ├── ordering/
    │   ├── GLOSSARY.md
    │   └── docs/adr/                  ← context-specific decisions
    └── billing/
        ├── GLOSSARY.md
        └── docs/adr/
```

## Braintrust domain concepts

Use these terms as defined in `GLOSSARY.md`. The concepts that matter most:

- **Conversation**: a named thread of **Messages** the user can create, rename, delete, and search.
- **Message**: one turn in a **Conversation** (user prompt or assistant answer).
- **Orchestrator**: the configurable OpenRouter-accessible model that inspects a prompt and chooses a swarm strategy.
- **Swarm** (also **Council**): the behind-the-scenes multi-model workflow that produces one assistant answer.
- **Direct**: swarm mode for simple prompts; one model answers without a council.
- **Collaborate**: swarm mode that assigns complementary roles, cross-critiques, and refines.
- **Compete**: swarm mode that gathers independent candidate answers, then judges and synthesizes.
- **Swarm Trace**: the persisted structured record of plan, mode, participants, outputs, critiques, and latency/token metadata. Shown as a collapsible drawer on each assistant **Message**.
- **Provider**: a model vendor or gateway (OpenRouter, OpenAI, xAI, Anthropic, or a custom OpenAI-compatible endpoint).
- **Subscription**: an OAuth-connected plan (OpenAI "Sign in with ChatGPT", xAI SuperGrok / X Premium+).
- **API Key**: a named, enableable credential for a **Provider**, stored encrypted at rest.
- **Roster**: the set of frontier models the **Orchestrator** may invoke.

## Use the glossary's vocabulary

When your output names a domain concept (in an issue title, a refactor proposal, a hypothesis, a test name), use the term as defined in `GLOSSARY.md`. Don't drift to synonyms the glossary explicitly avoids.

If the concept you need isn't in the glossary yet, that's a signal: either you're inventing language the project doesn't use (reconsider) or there's a real gap (note it for `/domain-modeling`).

## Flag ADR conflicts

If your output contradicts an existing ADR, surface it explicitly rather than silently overriding:

> _Contradicts ADR-0007 (event-sourced orders), but worth reopening because…_
