# Security

## Authentication

- Local users authenticate with Argon2id password hashes.
- Access tokens are short-lived JWTs.
- Refresh tokens are rotated and stored as SHA-256 hashes.
- Project API keys are shown once and stored as SHA-256 hashes.

## Authorisation

Roles: owner, administrator, developer, viewer. Write operations require developer or higher. API key and session handlers load resources with the authenticated `organisation_id`. Cross-tenant lookups return not found.

## Network controls

Provider base URLs must use HTTP or HTTPS and match `TRUSTED_PROVIDER_HOSTS`. Resolved private addresses are rejected unless `ALLOW_LOCAL_PROVIDERS=true`. Redirects are disabled on provider HTTP clients.

## Data handling

- Secrets are never written to logs.
- Trace payloads are redacted and truncated.
- Hidden chain-of-thought is not collected.
- Request bodies are size-limited.
- CORS origins come from configuration.

## Secrets

Set `JWT_SECRET` to a unique value of at least 32 characters outside demo mode. Do not commit `.env`. Provider API keys belong in environment variables or project configuration, not in source control.
