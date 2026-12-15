PRETTIER ?= $(if $(shell command -v prettier),prettier,npx --yes prettier@3)
MD := "**/*.md"

.PHONY: fmt check

fmt:
	$(PRETTIER) --write $(MD)

check:
	$(PRETTIER) --check $(MD)
