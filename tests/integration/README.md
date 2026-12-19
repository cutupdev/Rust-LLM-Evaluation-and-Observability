# Integration tests

These tests talk to real Postgres, Redis, and a running API. They skip when the matching environment variables are absent, so `cargo test --workspace` still works in a unit-test-only environment.

```bash
# persistence
set DATABASE_URL=postgres://eval:eval@127.0.0.1:5432/llm_eval
set REDIS_URL=redis://127.0.0.1:6379
cargo test -p persistence --test postgres_redis

# HTTP flows against a running API and worker
set API_BASE_URL=http://127.0.0.1:8080
cargo test -p api --test http_flow
```

CI starts Postgres and Redis as service containers. Paid LLM API keys are not required; demo mode uses the mock provider.
