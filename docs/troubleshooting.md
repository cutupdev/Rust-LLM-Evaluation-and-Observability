# Troubleshooting

## API will not start

- Confirm Postgres and Redis are reachable with `DATABASE_URL` and `REDIS_URL`.
- `GET /health/live` should return 200 even if you only need process liveness.
- `GET /health/ready` fails if Postgres or Redis ping fails.

## Migrations fail

The API runs migrations on startup. Check that the database user can create tables and that `pgcrypto` can be created.

## Evaluations stay queued

Start the worker (`cargo run -p worker`). Jobs are stored in Postgres and delivered through the Redis stream `jobs`.

## Dashboard cannot reach the API

Set `NEXT_PUBLIC_API_BASE_URL` and include the dashboard origin in `CORS_ORIGINS`.

## Provider calls fail

Demo mode uses the mock provider and needs no API keys. Real providers require keys and an allowlisted host. Local Ollama requires `ALLOW_LOCAL_PROVIDERS=true`.

## Windows local development

If Docker is unavailable, run portable Postgres and Redis, then start `api` and `worker` with environment variables from `.env.example`.
