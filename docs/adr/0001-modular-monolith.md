# ADR 0001: Modular monolith with a separate worker

## Status

Accepted

## Context

The platform needs HTTP APIs, evaluation, tracing, and a dashboard. Evaluation and judge calls are slower and more failure-prone than CRUD requests.

## Decision

Ship one Cargo workspace with library crates, an `api` binary, and a `worker` binary. Do not split datasets, experiments, or tracing into independent network services.

## Consequences

- Local development stays simple: two Rust processes plus Postgres and Redis.
- Evaluation load can scale by adding worker replicas without changing the API contract.
- Cross-crate calls remain in-process, which keeps transactions and typing straightforward.
- Independent deployability of every domain is deferred until operational evidence requires it.
