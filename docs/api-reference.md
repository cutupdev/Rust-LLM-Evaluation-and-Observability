# API reference

Base path: `/api/v1`. Authenticate with `Authorization: Bearer <access_token>` or a project API key.

OpenAPI UI: `/docs`.

## Auth

- `POST /api/v1/auth/register`
- `POST /api/v1/auth/login`
- `POST /api/v1/auth/refresh`

## Projects

- `POST /projects`
- `GET /projects`
- `GET /projects/{id}`
- `PATCH /projects/{id}`

## Evaluations

- `POST /evaluations?project_id=`
- `POST /evaluations/batch?project_id=`
- `GET /evaluations?project_id=`
- `GET /evaluations/{id}`
- `POST /evaluations/{id}/cancel`

## Traces

- `POST /traces?project_id=`
- `POST /traces/batch?project_id=`
- `GET /traces?project_id=`
- `GET /traces/{id}?project_id=`
- `POST /spans?project_id=`

## Datasets, experiments, prompts, analytics

See the OpenAPI document for request bodies. List endpoints accept `limit` and `cursor`. Errors return:

```json
{"error":{"code":"validation_error","message":"...","request_id":"..."}}
```

Health: `GET /health/live`, `GET /health/ready`, `GET /metrics`.
