# Architecture

## Overview

The platform is an LLM evaluation and observability system. Client applications send traces and evaluation requests. The API authenticates the caller, persists data, and enqueues long-running work. Workers execute evaluations, experiments, and aggregations. The dashboard reads the same APIs.

```mermaid
flowchart LR
  Apps[LLM apps and agents] -->|SDK / REST| API[API server]
  Dash[Next.js dashboard] -->|REST| API
  API --> PG[(PostgreSQL)]
  API --> Redis[(Redis)]
  API --> Providers[LLM providers]
  Worker[Evaluation worker] --> Redis
  Worker --> PG
  Worker --> Providers
  API --> OTEL[OTel Collector]
  Worker --> OTEL
  Prom[Prometheus] --> API
  Grafana[Grafana] --> Prom
  Jaeger[Jaeger] --> OTEL
```

## Request path

1. Tower middleware assigns a request ID, applies CORS, body limits, timeouts, and tracing.
2. Authentication resolves a user session or project API key.
3. Authorisation checks organisation membership and role.
4. Handlers validate payloads and call application services.
5. Persistence writes tenant-scoped rows.
6. Asynchronous work is recorded in `background_jobs` and published to Redis Streams.

## Evaluation path

```mermaid
sequenceDiagram
  participant C as Client
  participant A as API
  participant P as PostgreSQL
  participant R as Redis
  participant W as Worker
  participant L as LLM provider
  C->>A: POST /api/v1/evaluations
  A->>P: insert evaluation_run + job
  A->>R: XADD evaluation stream
  A-->>C: 202 run id
  W->>R: XREADGROUP
  W->>L: optional judge / embedding call
  W->>P: persist metrics and status
  C->>A: GET /api/v1/evaluations/{id}
  A->>P: tenant-scoped read
  A-->>C: results
```

## Trace path

Traces are accepted in batches, size-limited, sampled, and redacted before persistence. Spans form a tree through `parent_span_id`. The platform records observable inputs, outputs, tool calls, token usage, and errors. Hidden chain-of-thought is not stored.

## Multi-tenancy

Organisations own projects. Users belong to organisations with a role: owner, administrator, developer, or viewer. API keys are project-scoped. Handlers never load a resource by ID alone; they also constrain `organisation_id`.

## Runtime processes

| Process | Responsibility |
| --- | --- |
| `api` | REST, auth, ingestion, queries, OpenAPI, metrics |
| `worker` | Evaluation, experiments, aggregation, retries, stale job recovery |
| `dashboard` | Operator UI |
| Postgres | Authoritative state |
| Redis | Streams, rate limits, cache, heartbeats |

## Failure handling

- Provider calls use timeouts, exponential backoff with jitter, and circuit breaking.
- Jobs are at-least-once. Handlers are idempotent on job ID and evaluation run ID.
- Partial batch failures are stored per item; the parent run is marked `partial` when some items fail.
- Shutdown stops accepting new HTTP requests and waits for in-flight worker jobs up to a configured deadline.

## Data retention

Trace payloads and evaluation artifacts are retained according to `TRACE_RETENTION_DAYS` and `EVALUATION_RETENTION_DAYS`. A worker job deletes expired rows in batches.
