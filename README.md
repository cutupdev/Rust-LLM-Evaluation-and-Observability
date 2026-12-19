# LLM Evaluation and Observability

A Rust platform for evaluating, tracing, and monitoring LLM applications, RAG pipelines, and agent workflows.

It includes an Axum API, a background evaluation worker, PostgreSQL persistence, Redis job delivery, a Rust SDK, and a Next.js dashboard.

## Features

- Multi-provider LLM access: mock, OpenAI, Anthropic, Ollama, OpenAI-compatible
- Deterministic, semantic, RAG, and LLM-as-a-judge evaluation
- Hallucination detection with structured claim classifications
- Hierarchical traces and spans
- Dataset versioning, prompt versioning, and experiment comparison
- Token usage and decimal cost tracking
- Project API keys, JWT auth, and tenant isolation

Judge and hallucination scores are estimates, not guaranteed ground truth.

## Architecture

```mermaid
flowchart LR
  SDK[Rust SDK / apps] --> API[API server]
  UI[Dashboard] --> API
  API --> PG[(PostgreSQL)]
  API --> Redis[(Redis Streams)]
  Worker[Evaluation worker] --> Redis
  Worker --> PG
  Worker --> LLM[LLM providers]
```

The API stays responsive by enqueueing evaluation and experiment work. Postgres is the source of truth. Redis delivers jobs at least once; handlers are idempotent.

## Stack

Rust, Tokio, Axum, SQLx, Redis, PostgreSQL, Next.js, Prometheus, Grafana, OpenTelemetry, Jaeger.

## Quick start

### Docker

```bash
cp .env.example .env
docker compose up --build
```

### Local processes

1. Start PostgreSQL and Redis.
2. Copy `.env.example` to `.env`.
3. Run:

```bash
cargo run -p api
cargo run -p worker
cd dashboard && npm install && npm run dev
```

Demo login: `demo@example.local` / `demo-password-change-me`.

The API seeds a demo organisation, project, synthetic datasets, and prints `DEMO_API_KEY` once.

## Configuration

All runtime settings come from environment variables. See `.env.example`. Do not commit secrets. Set a unique `JWT_SECRET` outside local demo use.

To call a real provider, set `DEFAULT_PROVIDER=openai` and `OPENAI_API_KEY`. Local Ollama requires `ALLOW_LOCAL_PROVIDERS=true`.

## API example

```bash
curl -X POST http://localhost:8080/api/v1/auth/login \
  -H "content-type: application/json" \
  -d '{"email":"demo@example.local","password":"demo-password-change-me"}'
```

```bash
curl -X POST "http://localhost:8080/api/v1/evaluations?project_id=$PROJECT_ID" \
  -H "authorization: Bearer $TOKEN" \
  -H "content-type: application/json" \
  -d '{"input":"capital of France","output":"Paris","expected_output":"Paris","metrics":["exact_match","rouge_l"]}'
```

Swagger UI: [http://localhost:8080/docs](http://localhost:8080/docs)

## SDK example

```bash
API_KEY=leo_... PROJECT_ID=... cargo run -p sdk --example basic_instrumentation
```

Other examples: `rag_evaluation`, `agent_tool_tracing`, `batch_dataset_evaluation`.

## Metrics

Deterministic metrics include exact match, ROUGE-L, token F1, JSON checks, and latency/token thresholds. Semantic and RAG metrics are documented in [docs/evaluation-metrics.md](docs/evaluation-metrics.md).

## Tests

```bash
cargo test --workspace
cd dashboard && npm test
```

CI uses the mock provider. Paid API keys are not required.

Integration tests need Postgres and Redis. HTTP tests need a running API:

```bash
set API_BASE_URL=http://127.0.0.1:8080
cargo test -p api --test http_flow
```

## Benchmarks

On 2026-12-19, Criterion measured in-process metric time on Windows with an Intel Core i5-8500: `rouge_l` 4.04 µs and `token_f1` 3.68 µs. Details are in [benchmarks/results/metrics.md](benchmarks/results/metrics.md). These are not throughput claims.

## Security

See [docs/security.md](docs/security.md). Provider URLs are allowlisted to reduce SSRF risk. Trace payloads are redacted.

## Limitations

- Hallucination detection is lexical and can miss paraphrases.
- JSON schema checks implement a subset of JSON Schema.
- Hugging Face Candle inference is optional and not required for the default mock/demo path.
- Mock model pricing is zero, so demo cost totals stay at zero unless a priced provider is configured.
- Docker Compose files are included; this development machine did not have Docker available for a Compose run.

## Roadmap

- Optional Candle local inference
- Richer JSON Schema coverage
- Playwright coverage for every dashboard page

## Contributing

Open a pull request with tests for behaviour changes. Keep crate dependencies pointing toward `domain`.

## Contacts
- Telegram: https://t.me/JanusCutup
- Whatsapp: https://wa.me/18107102100

## Licence

MIT
