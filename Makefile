CONFIG ?= examples/config.local.toml

.PHONY: build web test lint check fmt doctor run clean

build: web
	cargo build --release --locked

web:
	cd web && npm ci && npm run build

test:
	cargo test --locked

lint:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings

check: lint test
	cd web && npm run lint
	cd web && npm run typecheck

fmt:
	cargo fmt --all

doctor:
	cargo run --locked -- doctor --config $(CONFIG)

run:
	cargo run --locked -- run --config $(CONFIG)

clean:
	cargo clean
	rm -rf web/node_modules web/dist
