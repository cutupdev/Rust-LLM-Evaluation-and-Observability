# Implementation Plan

This document records the starting state of the repository, the architecture chosen for the platform, crate boundaries, schema and API contracts, dependency constraints, and measurable acceptance criteria for each phase.

## Repository inspection

The workspace at `D:\Work\git_code\Rust_LLM` was empty at the start of implementation. There was no existing Rust workspace, dashboard, migration set, or documentation to preserve.

Local toolchain findings at inspection time:

- Rust, Cargo, Git, Node.js, Docker, PostgreSQL, and Redis were not on `PATH`.
- WSL was not installed.
- The process was not elevated.

The project is therefore created from scratch in this repository root.

## Product shape

The system is a modular monolith with two runtime processes:

1. **API server** (`api` crate): HTTP, authentication, ingestion, query APIs, OpenAPI.
2. **Evaluation worker** (`worker` crate): Redis Streams consumers for evaluation, experiments, aggregation, and recovery.

Shared domain logic lives in library crates. The Next.js dashboard and Rust SDK are clients of `/api/v1`.

## Crate dependency graph

```text
config
domain
persistence -> domain
security    -> domain
providers   -> domain, config
evaluation  -> domain, providers
hallucination -> domain
datasets    -> domain, persistence
experiments -> domain, persistence
observability -> domain, config
sdk         -> domain
worker      -> config, domain, persistence, providers, evaluation, hallucination, experiments, observability
api         -> config, domain, persistence, security, providers, evaluation, datasets, experiments, observability
```

## Phase status

### Phase 1: Foundation

Implemented: workspace, env config, domain models, Axum server, migrations, Redis integration, JSON logging, health endpoints.

### Phase 2: Providers

Implemented: provider trait, mock/OpenAI/Anthropic/Ollama/OpenAI-compatible clients, retries, timeouts, token usage, decimal cost.

### Phase 3: Evaluation

Implemented: deterministic, semantic, judge, and RAG metrics; hallucination detection; persisted results; background jobs.

### Phase 4: Observability

Implemented: trace/span ingestion, Prometheus metrics, redaction, Rust SDK and examples.

### Phase 5: Experimentation

Implemented: datasets, JSONL/CSV import/export, prompt versions, experiments, comparison and regression flags.

### Phase 6: Dashboard

Implemented: login and live pages for overview, traces, evaluations, datasets, experiments, and settings.

### Phase 7: Hardening

Implemented: auth, tenant-scoped queries, SSRF allowlisting, Docker Compose, CI workflow, documentation.

## Verification recorded on 2026-12-19

Machine: Windows 10.0.26200, Intel Core i5-8500, 16 GB RAM, rustc 1.100.1, GNU toolchain.

- `cargo fmt --all -- --check` succeeded.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` succeeded.
- `cargo test --workspace` succeeded, including Postgres/Redis persistence tests.
- API and worker started against local PostgreSQL and Redis.
- Mock evaluation, judge evaluation, hallucination classification, traces, experiments, comparison, cancellation, tenant isolation, SDK examples, and dashboard pages were exercised against the live API.
- Criterion `rouge_l` and `token_f1` results are in `benchmarks/results/metrics.md`.

Docker Compose and GitHub Actions were not executed on this machine because Docker was unavailable.
