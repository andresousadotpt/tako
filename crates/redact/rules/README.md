# Redaction rules

The rules `tako-redact` uses to find secrets in text. Most come from [gitleaks](https://github.com/gitleaks/gitleaks), unchanged. tako adds a few of its own.

| File                           | What it is                                      |
| ------------------------------ | ----------------------------------------------- |
| [gitleaks.toml](gitleaks.toml) | gitleaks' default rules, `config/gitleaks.toml` |
| [tako.toml](tako.toml)         | tako's own rules, in the same format            |
| [LICENSE](LICENSE)             | gitleaks' MIT license. Ship it with the credits |

## Source

| What    | Value                                                                               |
| ------- | ----------------------------------------------------------------------------------- |
| Release | gitleaks v8.30.1, 2026-03-21                                                        |
| Commit  | `83d9cd684c87d95d656c1458ef04895a7f1cbd8e`                                          |
| SHA-256 | `e163e53b9e7e8a8511e77271e2b323ed057759542a6d988258afe3a1fa329caf`                  |
| License | MIT, which allows MIT distribution ([ADR 0015](../../../docs/adrs/0015-license.md)) |
| Read on | 2026-12-19                                                                          |

gitleaks generates `gitleaks.toml` from Go code in `cmd/generate/config/rules`. tako takes the generated file as it is.

## tako's own rules

gitleaks looks for values of 10 characters or more. tako's rules also find a short password:

- after a word like `password`, `passwd`, or `pwd`, and an `=` or a `:`
- after a flag like `--password`
- in a link, like `postgres://me:<password>@db`

A value with only letters stays, unless it's in a link. In code, `password: String` is a type, not a password.

## What tako uses

`redact` reads text, not files or commits. So it uses part of each rule:

- **Used:** `regex`, `secretGroup`, `entropy`, `keywords`, and allowlist `regexes`, `regexTarget`, `stopwords`, and `condition`.
- **Skipped:** rules with a `path`, allowlists that need a path or commit with `condition = "AND"`, and gitleaks' decoding of base64 and other encodings.

Go's regex syntax reads a `{` that doesn't start a count, like `${name}`, as a plain character. Rust's `regex` doesn't, so `tako-redact` escapes it first. `\w`, `\b`, and `\s` match ASCII only, as in Go.

## Update

1. Pick a gitleaks release tag. Check that its license is still MIT.
2. Download `config/gitleaks.toml` and `LICENSE` at that tag into this folder.
3. Update the table in [Source](#source).
4. Run `cargo test -p tako-redact`. The tests check that every rule compiles, that known token formats go, and that normal text stays.
