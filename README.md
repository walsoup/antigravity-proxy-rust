# Antigravity Proxy (Rust)

> [!CAUTION]
> ![ACCOUNT BAN RISK](https://img.shields.io/badge/WARNING-HIGH_RISK_OF_PERMANENT_GOOGLE_ACCOUNT_BAN-D90429?style=for-the-badge&labelColor=8B0000)
>
> **Using this proxy will almost certainly get your Google account flagged, suspended, or permanently banned.**
>
> This project hits undocumented internal Google Cloud PA endpoints (`v1internal:streamGenerateContent`), rotates OAuth credentials across accounts, and emulates official client traffic. Doing this directly violates Google's Terms of Service.
>
> - **Never use a primary Google account.** Assume any account added to `antigravity-accounts.json` is disposable. (If you burn an account tied to your Gmail, Drive, Photos, or Cloud billing, Google will not give it back.)
> - **Educational and research purposes only.** This repository documents OpenAI to Google PA protocol translation, SSE framing, and the Rust port architecture. It is not meant for daily or production use.
> - **Use at your own risk.** Provided as-is with no warranty. The author takes zero responsibility for banned accounts, revoked subscriptions, or lost data.

![Antigravity Console dashboard: model clusters, playground, endpoints, settings](docs/assets/demo.gif)

Recorded against a fresh server with no accounts configured, so the clusters show 0/0 nodes. Add accounts per [Setup & Configuration](#setup--configuration) to light them up.

A high-performance Rust port of the **Antigravity Proxy** (originally built in Bun/TypeScript). It translates OpenAI-compatible chat completion payload requests into Google Cloud PA API calls (`v1internal:streamGenerateContent`) with advanced account rotation, capabilities classification, response streaming, loop interception, and credit quota tracking.

## Key Features

-   **OpenAI to Google PA Translation**: Emulates `/v1/chat/completions` (streaming & non-streaming) translating to Google's internal APIs.
-   **Intelligent Account Rotation**: Double-checked concurrent token refreshing, health-scoring, sticky sessions, and cooldown management across `cli` and `sandbox` account pools.
-   **Search Interception & Synthetic Grounding**: Intercepts Google Search tool calls to execute factual queries dynamically or inject context before main execution.
-   **Infinite Loop Detection**: Fast pattern window scan detector to stop repetitive cycles early and seamlessly resume generation.
-   **Static Admin Dashboard**: Real-time credit monitoring, account diagnostics, strategy adjustments, and console output visualization.
-   **Password Authorization**: Access control using `PROXY_PASSWORD` or configuration settings.

## Performance & Codebase Benchmarks

The port from Bun/TypeScript to Rust achieved a massive optimization and consolidation footprint:

### Real-World Metrics (Measured on Termux)

| Metric | Original Bun/TypeScript | Ported Rust (Cargo) | Change |
|---|---|---|---|
| **Source Directory Files** | 30 files (nested across 5 folders) | **6 files** (flat in `src/`) | **-80% file reduction** |
| **Disk/Deployment Size** | ~120 - 150 MB (Bun runtime + 30MB `node_modules`) | **13 MB** (Fully self-contained standalone binary) | **~90% smaller footprint** |
| **Memory Usage (Idle RSS)** | ~48 MB RAM | **~19 MB RAM** | **~60% RAM reduction** |
| **HTTP Request Latency** | ~7.7 ms | **~2.6 ms** | **3x faster response times** |

*Note: Latency benchmark was performed over 50 consecutive local loopback requests to the `/health` endpoint to isolate runtime processing overhead from network lag.*

### Simplified Architecture

All complex logic—including token rotation, PKCE verifiers, synthetic search routing, and custom SSE framing—was simplified from multiple scattered files into 5 cohesive Rust modules (`config`, `auth`, `utils`, `quota`, `lib`) managed by a single entry point (`main`).

---

## Prerequisites

-   Rust & Cargo installed (edition 2024)
-   Google Cloud OAuth credential setups

---

## Setup & Configuration

1. Place your configuration settings in `config.json` inside the root folder.
2. Place your target accounts configuration in `antigravity-accounts.json` inside the root folder.

Example `.env` environment variables:
```bash
PORT=3000
PROXY_PASSWORD="your_password"
```

---

## Getting Started

### Start the Server (Dev mode)
```bash
PORT=3000 PROXY_PASSWORD="your_password" cargo run
```

### Start the Server (Release mode)
```bash
PORT=3000 PROXY_PASSWORD="your_password" cargo run --release
```

### Scan & Discover Models
```bash
cargo run --release -- --scan-models
```

The admin interface will be available at `http://localhost:3000/frontend/`.

---

## Supported Models & Families

The proxy dynamically discovers and exposes models via `/v1/models` from upstream accounts. Quotas and cooldowns are unified into modern families:

### Unified Model Families
-   **Gemini** - Unified rolling 5-hour and weekly quota for all Gemini models (Flash, Pro, Lite, tiered reasoning variants).
-   **Claude/GPT** - Unified quota for Claude Opus, Sonnet, and GPT models.

### Key Models & Aliases
-   `gemini-4-argon` - Gemini 4 Argon flagship reasoning (unified 1M input+output window, sync ceiling 65K; `-high`/`-medium`/`-low` select thinkingLevel, default `medium`; GA 2026-10-13)
-   `gemini-4-hydrogen-sonar` - Gemini 4 Hydrogen Sonar (M578, live on the sandbox catalogue 2026-11-20; 1M context, 65K output, thinking/images/video/tools; default thinkingLevel `low`)
-   `gemini-4-neon` / `gemini-4-hydrogen` / `gemini-4-carbon` - Gemini 4 family advertised by Antigravity 2.33 (1M context, 262K output); currently plan-gated upstream (Pro/Ultra; Carbon is Ultra-only) and return an upstream error until the subscription tier is active
-   `gemini-live` - Gemini Live alias (resolves to stable `gemini-3.8-live`; best-effort text passthrough — realtime voice needs the Live WebSocket API, see `docs/live-models-research.md`)
-   `gemini-3.8-live` / `-extended-thinking` - Live voice models (stable Sep 2026; only extended-thinking takes a thinking level)
-   `gemini-3.5-transcribe-live` / `gemini-3.5-live-translate-preview` - Live speech-to-text / translation (recognized, non-reasoning)
-   `gemini-flash` - Gemini Flash family (supports adaptive reasoning tiers: `-high`, `-medium`, `-low`, `-tiered`)
-   `gemini-pro` / `gemini-pro-agent` - Gemini Pro family
-   `gemini-3.8-flash-high` / `-medium` / `-low` / `-tiered` - Gemini 3.8 Flash tiers (M318/M319/M320/M322, live-verified 2026-10-12)
-   `gemini-3.7-flash-high` / `-medium` / `-low` / `-tiered` - Gemini 3.7 Flash tiers (M298/M299/M300/M301, live-verified 2026-10-12)
-   `claude-opus-5.5` - Claude Opus 5.5
-   `claude-sonnet-5.5` - Claude Sonnet 5.5
-   `gpt-oss-120b-medium` - GPT OSS 120B Medium
-   *All live and canary models discovered automatically via `--scan-models` or the dashboard scanner.*

### Claude & Other Family Aliases
-   `claude-opus-4-6-thinking` - Claude Opus 4.6 Thinking
-   `claude-sonnet-4-6` - Claude Sonnet 4.6
-   `gpt-oss-120b-medium` - GPT OSS 120B Medium
-   `m50` - M50

### Obscured & Special Model Endpoints
-   `tab_jump_flash_lite_preview` - Tab Jump Flash Lite Preview
-   `tab_flash_lite_preview` - Tab Flash Lite Preview
-   `chat_23310-embedding` - Chat 23310 Embedding
-   `chat_20706-embedding` - Chat 20706 Embedding

---

## Testing
Run the unit test suite:
```bash
cargo test
```
