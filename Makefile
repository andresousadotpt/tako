PRETTIER := node_modules/.bin/prettier
ZIZMOR ?= $(if $(shell command -v zizmor),zizmor,pipx run zizmor==1.33.1)
MD := "**/*.md"

.PHONY: fmt check check-md check-rust check-workflows

node_modules: package.json package-lock.json
	npm ci --ignore-scripts

fmt: node_modules
	$(PRETTIER) --write $(MD)
	cargo fmt --all

check: check-md check-rust

check-md: node_modules
	$(PRETTIER) --check $(MD)

check-rust:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked
	cargo deny check

check-workflows:
	@test -n "$$GH_TOKEN" || { echo "Set GH_TOKEN so zizmor runs its online audits." >&2; exit 1; }
	$(ZIZMOR) .github
