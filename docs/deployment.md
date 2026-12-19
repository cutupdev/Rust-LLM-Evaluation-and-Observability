# Deployment

## Docker Compose

Copy `.env.example` to `.env` and change `JWT_SECRET` before any shared deployment.

```bash
docker compose up --build
```

Optional observability stack:

```bash
docker compose --profile observability up --build
```

Services:

- API: http://localhost:8080
- Dashboard: http://localhost:3000
- Swagger: http://localhost:8080/docs
- Grafana (profile): http://localhost:3001
- Jaeger (profile): http://localhost:16686

The API container runs as a non-root user and applies migrations on startup.

## Health checks

```bash
curl http://localhost:8080/health/live
curl http://localhost:8080/health/ready
```
