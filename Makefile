.PHONY: dev test fmt clippy migrate seed api worker dashboard compose compose-full

dev:
	cargo run -p api

api:
	cargo run -p api

worker:
	cargo run -p worker

fmt:
	cargo fmt --all

clippy:
	cargo clippy --workspace --all-targets --all-features -- -D warnings

test:
	cargo test --workspace

migrate:
	cargo run -p api

dashboard:
	cd dashboard && npm run dev

compose:
	docker compose up --build

compose-full:
	docker compose --profile observability up --build
