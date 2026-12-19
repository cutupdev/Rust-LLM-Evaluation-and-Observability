# ADR 0002: PostgreSQL as source of truth, Redis for coordination

## Status

Accepted

## Context

The system stores tenant data, traces, evaluation results, and job state. It also needs low-latency rate limiting and a durable work queue.

## Decision

- PostgreSQL stores authoritative records, including job status.
- Redis Streams deliver jobs to workers.
- Redis also holds rate-limit counters, short-lived cache entries, and worker heartbeats.

## Consequences

- A Redis outage delays new job execution; completed results remain in Postgres.
- Job handlers must be idempotent because Streams provide at-least-once delivery.
- JSONB is used for span metadata and metric details without abandoning relational keys and indexes.
- pgvector is optional and used only when embedding evaluation is enabled.
