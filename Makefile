CONFIG ?= examples/config.local.toml

.PHONY: build web test lint check fmt doctor run installer docker clean

build: web
	cargo build --release --locked

web:
	cd web && npm ci && npm run build

test:
	cargo test --locked

lint:
	cargo fmt --all -- --check
	cargo clippy --locked --all-targets -- -D warnings

installer:
	bash -n install.sh
	@if command -v shellcheck >/dev/null 2>&1; then shellcheck install.sh; else echo "shellcheck tidak terpasang; lewati"; fi

check: lint test installer
	cd web && npm run lint
	cd web && npm run typecheck

fmt:
	cargo fmt --all

doctor:
	cargo run --locked -- doctor --config $(CONFIG)

run:
	cargo run --locked -- run --config $(CONFIG)

docker:
	docker build -t monitoring-rust:dev .

clean:
	cargo clean
	rm -rf web/node_modules web/dist
