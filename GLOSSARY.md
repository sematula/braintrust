# Braintrust

Braintrust is a self-hosted chat application that answers each user prompt with a behind-the-scenes multi-model swarm and presents a clean final answer plus an inspectable trace.

## Language

### Conversation

**Conversation**:
A named, searchable thread of **Messages** owned by the single local user.
_Avoid_: Chat, session, thread (when referring to the persisted object)

**Message**:
One turn in a **Conversation**: either a user prompt or an assistant answer.
_Avoid_: Chat message, bubble, completion

**Composer**:
The input surface where the user writes a prompt and sends or stops a **Swarm** run.
_Avoid_: Input box, prompt bar

### Swarm

**Swarm**:
The behind-the-scenes multi-model workflow that turns one user prompt into one assistant **Message**.
_Avoid_: Pipeline, agent loop, multi-agent (unless referring to a specific **Roster** member)

**Council**:
A synonym for **Swarm** when emphasizing the group of frontier models deliberating together.
_Avoid_: Committee, ensemble (unless quoting an external paper)

**Orchestrator**:
The configurable OpenRouter-accessible model that inspects a prompt plus **Conversation** context and chooses a swarm strategy. In current settings this is the **Planning model**.
_Avoid_: Router, planner, dispatcher

**Planning model**:
The OpenRouter-accessible model that inspects a prompt plus **Conversation** context and produces the **Orchestrator** plan.
_Avoid_: Router, dispatcher

**Synthesis model**:
The OpenRouter-accessible model that writes the final **Collaborate** refine step and the final **Compete** judge/synthesis step.
_Avoid_: Summarizer (when referring to the configured model), judge model

**Direct**:
**Swarm** mode for simple or trivial prompts: one model answers without a council.
_Avoid_: Single-shot, passthrough, fast path

**Collaborate**:
**Swarm** mode that assigns complementary roles to frontier models, cross-critiques their work, and refines a shared answer.
_Avoid_: Debate (when the intent is cooperation), brainstorm

**Compete**:
**Swarm** mode that has multiple frontier models independently produce candidate answers, then judges and synthesizes the strongest result.
_Avoid_: Vote, tournament, bake-off

**Swarm Trace**:
The persisted structured record of an orchestrator plan, chosen mode, participating models, individual outputs and critiques, and latency/token metadata for one assistant **Message**.
_Avoid_: Log, debug dump, chain-of-thought

**Roster**:
The set of frontier models the **Orchestrator** may invoke for a **Swarm** run.
_Avoid_: Model list, fleet, pool

### Providers and credentials

**Provider**:
A model vendor or gateway Braintrust can call: OpenRouter, OpenAI, xAI, Anthropic, or a custom OpenAI-compatible endpoint.
_Avoid_: Vendor, backend, integration (when referring to the callable service)

**Subscription**:
An OAuth-connected paid plan used in place of (or in addition to) an **API Key**: currently OpenAI "Sign in with ChatGPT" and xAI SuperGrok / X Premium+.
_Avoid_: Account, login, plan (when referring to the stored connection)

**API Key**:
A named, enableable secret for a **Provider**, stored encrypted at rest.
_Avoid_: Token (when the secret is a static key), credential (unqualified)

**Credential**:
Any stored secret Braintrust uses to call a **Provider**: an **API Key** or a **Subscription** token pair.
_Avoid_: Secret (unqualified)

**Master Key**:
The `BRAINTRUST_MASTER_KEY` material used to encrypt **Credentials** at rest.
_Avoid_: Encryption password, app secret
