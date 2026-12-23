# Tags

tree-sitter queries that find the names in a file. tako uses them when no language server answers ([TDD 0015](../../../../../../docs/tdds/0015-code-intelligence.md#symbols-in-the-file)).

| File                             | Finds the names in                             |
| -------------------------------- | ---------------------------------------------- |
| [javascript.scm](javascript.scm) | JavaScript, and what TypeScript shares with it |
| [rust.scm](rust.scm)             | Rust                                           |
| [typescript.scm](typescript.scm) | TypeScript only, like interfaces and types     |
