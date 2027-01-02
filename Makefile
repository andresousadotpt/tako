PRETTIER := node_modules/.bin/prettier
ZIZMOR ?= $(if $(shell command -v zizmor),zizmor,pipx run zizmor==1.33.1)
MD := "**/*.md"
LINUX_TARGET := x86_64-unknown-linux-gnu
NEEDS_A_C_COMPILER_FOR_LINUX := -p tako
ON_LINUX := $(filter Linux,$(shell uname))
LINUX_CRATES := $(if $(ON_LINUX),$(NEEDS_A_C_COMPILER_FOR_LINUX)) -p takod -p tako-protocol -p tako-platform -p tako-redact -p tako-search -p tako-crash -p tako-trace -p tako-terminal
RELEASE_FOLDER := target/aarch64-apple-darwin/release
DEVELOPMENT_FOLDER := target/aarch64-apple-darwin/debug
MEASURE_START ?= --measure-start
START_LIMIT_MS ?= 300
TYPING_LIMIT_MS ?= 16
FILE_PATHS_LIMIT_MS ?= 16
SPEED_LIMITS := START_LIMIT_MS=$(START_LIMIT_MS) TYPING_LIMIT_MS=$(TYPING_LIMIT_MS) FILE_PATHS_LIMIT_MS=$(FILE_PATHS_LIMIT_MS)
ARGS ?=
BOT_AGENT ?= claude-code
BOT_MODEL ?=
LANGUAGE_SERVERS := crates/integration/language-servers
LANGUAGE_SERVER_TESTS := mac_language_servers mac_language_server_edits mac_language_server_calls mac_language_server_colors mac_language_server_hints mac_language_server_sandbox
TERMINALS_IN_RELEASE := --config 'profile.release.package.takod.debug-assertions=true'
APP_TESTS_WITH_TERMINALS := $(TERMINALS_IN_RELEASE) --config 'profile.release.package.tako-app.debug-assertions=true'

.PHONY: fmt check check-md check-comments check-rust check-linux check-speed check-scroll check-terminal check-typing check-workflows check-site site site-build test-mac test-coding-exercise test-language-servers test-git-lfs test-mac-keys install-language-servers check-language-servers test-hosts test-hosts-write test-hosts-push test-loops test-bots test-opencode test-gemini test-antigravity test-copilot test-texts test-e2e previews run-takod run-app notifier

node_modules: package.json package-lock.json
	npm ci --ignore-scripts

site/node_modules: site/package.json site/package-lock.json
	npm ci --ignore-scripts --prefix site
	@touch $@

fmt: node_modules
	$(PRETTIER) --write $(MD)
	cargo fmt --all

check: check-md check-comments check-rust

check-md: node_modules
	$(PRETTIER) --check $(MD)

check-comments:
	cargo run --locked --quiet $(if $(ON_LINUX),--target $(LINUX_TARGET)) -p tako-code-comments

check-site: site/node_modules
	npm --prefix site test
	npm --prefix site run build

site: site/node_modules
	npm --prefix site run dev -- --open

site-build: site/node_modules
	npm --prefix site run build

check-rust:
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --locked -- -D warnings
	cargo clippy --locked -p tako-app --test mac_keys -- -D warnings
	cargo test --workspace --locked --no-fail-fast
	cargo deny check

test-e2e:
	cargo build --locked -p takod
	cargo test --locked -p tako-integration --test e2e -- --ignored

check-linux:
	rustup target add $(LINUX_TARGET)
	LIBSQLITE3_SYS_USE_PKG_CONFIG=1 cargo check --locked --target $(LINUX_TARGET) $(LINUX_CRATES)

check-speed:
	cargo build --release --locked -p takod $(TERMINALS_IN_RELEASE)
	scripts/copy-build.sh $(RELEASE_FOLDER) takod
	cargo build --release --locked -p tako-app -p takod -p tako --features tako-app/measure
	cargo build --release --locked -p tako-redact --example speed
	cargo build --release --locked -p tako-search --example palette-speed
	cargo build --release --locked -p takod --example diff-speed --example notes-speed
	copy=$$(scripts/copy-build.sh $(RELEASE_FOLDER) tako-app tako) && $(SPEED_LIMITS) scripts/check-speed.sh $(RELEASE_FOLDER) $(MEASURE_START) "$$copy"

test-mac:
	cargo test --locked -p tako-integration --test mac --test bot_runs -- --ignored
	$(MAKE) test-coding-exercise
	$(MAKE) test-language-servers

test-coding-exercise:
	cargo test --locked -p takod --lib practice::try_it::real_sandbox -- --ignored
	cargo test --locked --no-fail-fast -p tako-integration --test practice_try_it --test mac_practice_try_it -- --ignored

test-language-servers:
	cargo test --locked --no-fail-fast -p tako-integration $(foreach test,$(LANGUAGE_SERVER_TESTS),--test $(test)) -- --ignored
	cargo test --locked -p tako-app --bin tako-app real_language_servers -- --ignored

test-git-lfs:
	cargo test --locked -p tako-app --bin tako-app git_lfs -- --ignored

test-mac-keys:
	cargo test --locked -p tako-app --test mac_keys

install-language-servers:
	rustup component add rust-analyzer rust-src
	npm ci --ignore-scripts --prefix $(LANGUAGE_SERVERS)

check-language-servers:
	scripts/check-language-servers.sh $(LANGUAGE_SERVERS)

test-hosts:
	cargo test --locked -p tako-integration --test hosts -- --ignored reads

test-hosts-write:
	cargo test --locked -p tako-integration --test hosts -- --ignored --nocapture writes

test-hosts-push:
	cargo test --locked -p tako-integration --test hosts_push -- --ignored --nocapture --test-threads=1 $(TESTS)

test-loops:
	LOOPS="$(LOOPS)" cargo test --locked -p tako-integration --test real_loops -- --ignored --nocapture

test-bots:
	BOT_AGENT="$(BOT_AGENT)" BOT_MODEL="$(BOT_MODEL)" cargo test --locked -p tako-integration --test real_bots -- --ignored --nocapture

test-opencode:
	cargo test --locked -p tako-integration --test real_opencode -- --ignored --test-threads=1

test-gemini:
	cargo test --locked -p tako-integration --test real_gemini -- --ignored --test-threads=1

test-antigravity:
	cargo test --locked -p tako-integration --test real_antigravity -- --ignored --test-threads=1

test-copilot:
	cargo test --locked -p tako-integration --test real_copilot -- --ignored --test-threads=1

test-texts:
	cargo test --locked -p tako-integration --test real_texts -- --ignored --nocapture

check-workflows:
	@test -n "$$GH_TOKEN" || { echo "Set GH_TOKEN so zizmor runs its online audits." >&2; exit 1; }
	$(ZIZMOR) .github

previews:
	cargo test --locked -p tako-app --bin tako-app previews -- --ignored --test-threads=1 --nocapture

run-takod:
	cargo build --locked -p takod -p tako -p tako-model
	@copy=$$(scripts/copy-build.sh $(DEVELOPMENT_FOLDER) takod tako tako-model) && exec "$$copy/takod" $(ARGS)

run-app:
	cargo build --locked -p tako-app
	@copy=$$(scripts/copy-build.sh $(DEVELOPMENT_FOLDER) tako-app) && exec "$$copy/tako-app" $(ARGS)

notifier:
	cargo build --locked -p tako-notifier
	@scripts/copy-build.sh $(DEVELOPMENT_FOLDER) tako-notifier

check-scroll:
	cargo test --release --locked -p tako-app --bin tako-app scroll_speed -- --ignored --nocapture

check-typing:
	cargo test --release --locked -p tako-app --bin tako-app typing_speed -- --ignored --nocapture

check-terminal:
	cargo test --release --locked $(APP_TESTS_WITH_TERMINALS) -p tako-app --bin tako-app terminal_tab::speed -- --ignored --nocapture --test-threads=1
