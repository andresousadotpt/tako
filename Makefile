PRETTIER ?= $(if $(shell command -v prettier),prettier,npx --yes prettier@3)
MD := "**/*.md"

.PHONY: fmt check check-md check-rust

fmt:
	$(PRETTIER) --write $(MD)
	cargo fmt --all

check: check-md check-rust

check-md:
	$(PRETTIER) --check $(MD)

check-rust:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo test --workspace --locked
	cargo deny check
