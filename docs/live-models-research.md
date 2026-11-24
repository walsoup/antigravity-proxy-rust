# Live Models Research (Nov 2026)

Research date: 2026-11-06. All claims below trace to the primary source URL
cited beside them (official Google docs / first-party API references).
Third-party claims are marked **[secondary]** and are not authoritative.

Note on canonical URLs: `ai.google.dev/gemini-api/docs/...` currently redirects
to `aistudio.google.com/docs/...`, and
`docs.cloud.google.com/vertex-ai/generative-ai/docs/live-api` currently
redirects to the Gemini Enterprise Agent Platform page. The redirect targets
below are the live canonical pages as fetched on the research date.

## 1. Gemini Live API models (Gemini Developer API / AI Studio docs)

### 1.1 Current model IDs

| Model ID | Status | Released | Source |
|---|---|---|---|
| `gemini-3.8-live` | Stable, default low-latency voice model, no shutdown date | Sep 15, 2026 (model page: Sep 2026) | [model page](https://aistudio.google.com/docs/models/gemini-3.8-live), [deprecations](https://aistudio.google.com/docs/deprecations), [models index](https://aistudio.google.com/docs/models) |
| `gemini-3.8-live-extended-thinking` | Stable, high-reasoning Live model, no shutdown date | Sep 15, 2026 (model page: Sep 2026) | [model page](https://aistudio.google.com/docs/models/gemini-3.8-live-extended-thinking), [deprecations](https://aistudio.google.com/docs/deprecations), [models index](https://aistudio.google.com/docs/models) |
| `gemini-3.5-transcribe-live` | GA speech-to-text Live model, no shutdown date | Aug 2026 | [deprecations](https://aistudio.google.com/docs/deprecations), [live-transcribe guide](https://aistudio.google.com/docs/live-api/live-transcribe), [models index](https://aistudio.google.com/docs/models) (also lists batch `gemini-3.5-transcribe`) |
| `gemini-3.5-live-translate-preview` | Preview speech-to-speech translation, no shutdown date | Jun 2026 | [deprecations](https://aistudio.google.com/docs/deprecations), [models index](https://aistudio.google.com/docs/models) |
| `gemini-3.1-flash-live-preview` | Legacy preview, earliest shutdown Nov 17, 2026, replacement `gemini-3.8-live` | Mar 11, 2026 (model page: Mar 2026) | [model page](https://aistudio.google.com/docs/models/gemini-3.1-flash-live-preview), [deprecations](https://aistudio.google.com/docs/deprecations) |
| `gemini-2.5-flash-native-audio-preview-12-2025` | Preview, earliest shutdown Nov 17, 2026, replacement `gemini-3.8-live` | Dec 12, 2025 | [deprecations](https://aistudio.google.com/docs/deprecations), [models index](https://aistudio.google.com/docs/models) |

Shutdown dates on the deprecations page are earliest possible dates, not exact
shutdown dates. Source: [deprecations](https://aistudio.google.com/docs/deprecations).

### 1.2 Older / retired Live IDs still referenced in official docs

| Model ID | Released | Shut down | Replacement | Source |
|---|---|---|---|---|
| `gemini-live-2.5-flash-preview` | Jun 17, 2025 | Dec 9, 2025 | `gemini-3.8-live` | [deprecations](https://aistudio.google.com/docs/deprecations) |
| `gemini-2.0-flash-live-001` | Apr 9, 2025 | Dec 9, 2025 | `gemini-3.8-live` | [deprecations](https://aistudio.google.com/docs/deprecations) |

`gemini-3.1-flash-live-preview` and
`gemini-2.5-flash-native-audio-preview-12-2025` are additionally still referenced
by the [model comparison table](https://aistudio.google.com/docs/live-api/capabilities)
and the [3.8 Live migration section](https://aistudio.google.com/docs/models/gemini-3.8-live)
("Migrating from Gemini 3.1 Flash Live").

### 1.3 Transport: Live WebSocket only, not GenerateContent

- The Live API is a stateful WebSocket API. The API reference Methods table
  lists exactly one session method:
  `WSS /ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent`
  (plus `POST /v1beta/auth_tokens` for ephemeral tokens). No
  `GenerateContent` / `streamGenerateContent` method is listed for Live.
  Source: [Live API reference](https://aistudio.google.com/api-reference/live).
- Full endpoint:
  `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent`.
  The session `setup` message carries the `model` string plus generation
  config, system instructions, and tools.
  Source: [Starting a Live session](https://aistudio.google.com/api-reference/live/bidi-generate-content).
- The Live API technical specifications table lists Protocol as "Stateful
  WebSocket connection (WSS)".
  Source: [Live API overview](https://aistudio.google.com/docs/live-api).
- Each Live model page carries a "Live API: supported" capability badge and
  points to the Live API guide as its documentation; none documents a
  GenerateContent path.
  Sources: [3.8 Live](https://aistudio.google.com/docs/models/gemini-3.8-live),
  [Extended Thinking](https://aistudio.google.com/docs/models/gemini-3.8-live-extended-thinking),
  [3.1 Flash Live Preview](https://aistudio.google.com/docs/models/gemini-3.1-flash-live-preview).
- **[secondary]** Third-party reports confirm non-Live models are rejected on
  this endpoint (e.g. `"models/gemini-2.5-flash is not found ... or is not
  supported for bidiGenerateContent"`), and that TTS-preview IDs silently fail
  the WebSocket upgrade. These are consistent with, but not stated in, the
  official docs.

### 1.4 Thinking / reasoning config per Live model

| Model | Thinking config | Source |
|---|---|---|
| `gemini-3.8-live` | Interleaved reasoning, fixed latency profile. `thinkingLevel` is NOT supported; omit from setup. Model page badge: "Supported (interleaved reasoning)". | [capabilities comparison](https://aistudio.google.com/docs/live-api/capabilities), [thinking guide](https://aistudio.google.com/docs/live-api/thinking), [model page](https://aistudio.google.com/docs/models/gemini-3.8-live) |
| `gemini-3.8-live-extended-thinking` | Configurable background reasoning: `thinking_level` `low` / `medium` / `high`; `minimal`/`MINIMAL` NOT supported. Supports thought summaries (`includeThoughts`) and async-only function calling. | [capabilities comparison](https://aistudio.google.com/docs/live-api/capabilities), [thinking guide](https://aistudio.google.com/docs/live-api/thinking), [model page](https://aistudio.google.com/docs/models/gemini-3.8-live-extended-thinking) |
| `gemini-3.1-flash-live-preview` | `thinkingLevel` (`minimal`, `low`, `medium`, `high`); defaults to `minimal` for lowest latency. Model page badge: Thinking supported. | [capabilities comparison](https://aistudio.google.com/docs/live-api/capabilities), [model page](https://aistudio.google.com/docs/models/gemini-3.1-flash-live-preview) |
| `gemini-2.5-flash-native-audio-preview-12-2025` | Uses `thinkingBudget` token budget. | [capabilities comparison](https://aistudio.google.com/docs/live-api/capabilities) |

Related protocol differences from the same comparison table: on 3.8/3.1 models
a single server event can carry multiple content parts (e.g. `inlineData` +
transcript), while on the 2.5 preview each server event carries only one part.
Source: [capabilities comparison](https://aistudio.google.com/docs/live-api/capabilities).

## 2. Vertex AI / Gemini Enterprise Agent Platform Live models

The supported-models table on the canonical Live API overview page lists:

| Model ID | Availability | Use case / features | Source |
|---|---|---|---|
| `gemini-3.8-live` | Generally available, Recommended | Low-latency voice agents, multilingual switching; native audio, transcriptions, VAD, affective dialog, proactive audio, tool use, live avatar | [Live API overview](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/live-api) |
| `gemini-live-2.5-flash-native-audio` | Generally available, Recommended | Low-latency voice agents, multilingual switching, emotional tone; same features minus live avatar | [Live API overview](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/live-api), [model page](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/gemini/2-5-flash-live-api) |
| `gemini-3.5-transcribe-live-preview` | Preview | Speech-to-text only (interim/final transcripts, language detection, timestamps, vocabulary biasing) | [Live API overview](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/live-api) |

Notes and ID discrepancies vs the Developer API:

- Vertex/Enterprise uses `gemini-live-2.5-flash-native-audio` (GA) where the
  Developer API uses `gemini-2.5-flash-native-audio-preview-12-2025` (preview,
  retiring Nov 17, 2026). These are distinct IDs on the two platforms.
  Sources: [Enterprise overview](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/live-api),
  [deprecations](https://aistudio.google.com/docs/deprecations).
- The Enterprise page lists `gemini-3.5-transcribe-live-preview`, while the
  Developer API lists GA `gemini-3.5-transcribe-live` (Aug 2026). Reported
  as-sourced; the Enterprise page may lag or use a Vertex-specific ID.
  Sources: [Enterprise overview](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/live-api),
  [deprecations](https://aistudio.google.com/docs/deprecations).
- The Enterprise 2.5 model page lists Thinking as "Not supported" for
  `gemini-live-2.5-flash-native-audio` (128K context, 64K max output).
  Source: [2.5 Flash Live model page](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/gemini/2-5-flash-live-api).
- Enterprise retirement dates cover support retirement on that platform only;
  models may remain accessible via the Gemini API under its own terms.
  Source: footnote on the [2.5 Flash Live model page](https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/gemini/2-5-flash-live-api).

## 3. Google Antigravity backend / model picker

### 3.1 Reasoning models in the picker (official)

From the official "Choose a model" page, selectable reasoning models by plan:

| Model | Free & Plus | Pro | Ultra | Enterprise | Source |
|---|---|---|---|---|---|
| Gemini 4 Argon | no | yes (paid/non-trial) | yes | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Gemini 3.8 Flash | yes | yes | yes | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Gemini 3.7 Flash | no | no | no | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Gemini 3.6 Flash | no | no | no | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Gemini 3.1 Pro | no | no | no | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Claude Sonnet 5.5 (thinking) | no | yes (non-trial) | yes | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Claude Opus 5.5 (thinking) | no | yes (non-trial) | yes | yes | [Choose a model](https://antigravity.google/docs/models/) |
| Claude Sonnet 4.6 (thinking) | yes | yes | no | no | [Choose a model](https://antigravity.google/docs/models/) |
| Claude Opus 4.6 (thinking) | yes | yes | no | no | [Choose a model](https://antigravity.google/docs/models/) |
| GPT-OSS-120b | yes | yes | yes | no | [Choose a model](https://antigravity.google/docs/models/) |

- Claude 4.6 variants and GPT-OSS-120b "will be removed on November 18, 2026".
  Source: [Choose a model](https://antigravity.google/docs/models/).
- The picker offers thinking levels Low / Medium / High to trade speed vs
  deeper reasoning. Source: [Choose a model](https://antigravity.google/docs/models/).
- The only "additional model" named (non-customizable, used by the stack) is
  Nano Banana 2 for generative image tasks.
  Source: [Choose a model](https://antigravity.google/docs/models/) ("Additional models").

### 3.2 Live models in Antigravity

- **No Live model appears in the documented model picker.** The picker lists
  reasoning models only (section 3.1).
  Source: [Choose a model](https://antigravity.google/docs/models/).
- Antigravity voice mode is "powered by the **Gemini Live** model": mic audio
  streams to Google servers where "the Gemini Live model recognizes what you
  say and generates the agent's spoken replies". **No exact model ID is
  published** on the page (no `gemini-*` ID string appears anywhere in it).
  Source: [Voice mode](https://antigravity.google/docs/voice-mode/).

### 3.3 `fetchAvailableModels` backend endpoint

- **No official Google documentation for `fetchAvailableModels` was found.**
  It lives under the `v1internal:*` Cloud Code internal API namespace, which
  Google does not publicly document; the official Antigravity docs describe
  only the user-facing picker (section 3.1).
- **[secondary]** Third-party reverse-engineering docs consistently describe it
  as `POST https://cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels`
  (also `daily-cloudcode-pa.googleapis.com`), returning active model
  definitions, quotas, and capabilities consumed by the IDE picker. These are
  community sources, not Google, and were not independently verified here.

### 3.4 Gemini 4 family in the 2.33 client catalogue (live-verified 2026-11-20)

The Antigravity 2.33.0 language server (`GetAvailableModels` /
`GetUserStatus` on its local Connect API) exposes four Gemini 4 entries that
`fetchAvailableModels` does not return while the account is on the free tier:

| Picker label | Placeholder | Context / output | Gating (client tag) |
|---|---|---|---|
| Gemini 4 Argon | M421 | 1,048,576 / 65,536 | Ultra and paid Pro |
| Gemini 4 Carbon | M670 | 1,048,576 / 262,144 | Ultra only |
| Gemini 4 Hydrogen | M529 | 1,048,576 / 262,144 | paid Pro and Ultra |
| Gemini 4 Neon | M536 | 1,048,576 / 262,144 | paid Pro and Ultra |
| *(no label)* Gemini 4 Hydrogen Sonar | M578 | 1,048,576 / 65,536 | enabled |

- Hydrogen Sonar is the only enabled member: it appears in the **sandbox**
  `fetchAvailableModels` catalogue, answers generations, and supports
  `thinkingConfig.thinkingLevel`, images, video, and function calling.
- The four plan-gated models are returned with `disabled: true` and tag
  `Unavailable`. **Google AI Pro (Code Assist) and Antigravity are separate
  products with separate entitlements:** a Google AI Pro account reports
  `paidTier: g1-pro-tier` in `loadCodeAssist`, but Antigravity's `currentTier`
  stays `free-tier` and the Gemini 4 models stay disabled. Unlocking them
  requires an Antigravity Pro/Ultra plan, not a Code Assist subscription.
  Direct `streamGenerateContent` calls to `gemini-4-neon`, `gemini-4-hydrogen`,
  `gemini-4-carbon`, and `gemini-4-argon` therefore return `404` on such an
  account, so the proxy advertises them but they are not usable yet.
- Upstream id strings present in the language-server binary:
  `gemini-4-argon` (+ `-high`/`-medium`/`-low`),
  `gemini-4-carbon` (+ `-high`/`-medium`/`-low`), and
  `gemini-4-hydrogen` (+ `-high`/`-medium`/`-low`/`-xhigh`). The client's
  model configs use a single bare id plus `thinkingLevel`, so the proxy maps
  caller suffixes to `thinkingConfig.thinkingLevel` instead of tier-split ids.

## 4. Source list (primary)

- https://aistudio.google.com/docs/models
- https://aistudio.google.com/docs/models/gemini-3.8-live
- https://aistudio.google.com/docs/models/gemini-3.8-live-extended-thinking
- https://aistudio.google.com/docs/models/gemini-3.1-flash-live-preview
- https://aistudio.google.com/docs/deprecations
- https://aistudio.google.com/docs/live-api
- https://aistudio.google.com/docs/live-api/capabilities
- https://aistudio.google.com/docs/live-api/thinking
- https://aistudio.google.com/docs/live-api/live-transcribe
- https://aistudio.google.com/api-reference/live
- https://aistudio.google.com/api-reference/live/bidi-generate-content
- https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/live-api
- https://docs.cloud.google.com/gemini-enterprise-agent-platform/models/gemini/2-5-flash-live-api
- https://antigravity.google/docs/models/
- https://antigravity.google/docs/voice-mode/
