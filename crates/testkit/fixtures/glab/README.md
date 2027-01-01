# Recorded `glab` output

What `fake-cli` answers when it stands in for `glab`. All data is sample data. The shapes come from the docs, not from a run. [TDD 0004](../../../../docs/tdds/0004-tests.md#recorded-gh-and-glab) explains the format.

| Fixture                                            | What it answers                                                           |
| -------------------------------------------------- | ------------------------------------------------------------------------- |
| [sign-in.yaml](sign-in.yaml)                       | Signed in, with the token in the Keychain                                 |
| [sign-in-plain-text.yaml](sign-in-plain-text.yaml) | Signed in, with the token in a plain text file                            |
| [signed-out.yaml](signed-out.yaml)                 | No login for the host                                                     |
| [sign-in-rejected.yaml](sign-in-rejected.yaml)     | The host rejects the token                                                |
| [sign-in-offline.yaml](sign-in-offline.yaml)       | The host doesn't answer                                                   |
| [open.yaml](open.yaml)                             | A new pull request from a branch in the same repo                         |
| [open-draft.yaml](open-draft.yaml)                 | The same one as a draft                                                   |
| [open-failed.yaml](open-failed.yaml)               | The same call when the host fails                                         |
| [open-fork.yaml](open-fork.yaml)                   | One from a fork                                                           |
| [find.yaml](find.yaml)                             | Three open pull requests from branches with the same name, in three repos |
| [find-none.yaml](find-none.yaml)                   | No open pull request                                                      |
| [find-fork-project.yaml](find-fork-project.yaml)   | The fork's project ID                                                     |
| [read.yaml](read.yaml)                             | An open pull request with its ETag, and a field tako doesn't know         |
| [read-merged.yaml](read-merged.yaml)               | A merged one with no text                                                 |
| [read-closed.yaml](read-closed.yaml)               | A closed draft                                                            |
| [read-not-modified.yaml](read-not-modified.yaml)   | A 304 for the same ETag                                                   |
| [read-missing.yaml](read-missing.yaml)             | A 404                                                                     |
| [read-token.yaml](read-token.yaml)                 | A sample token in the title and the text                                  |
| [read-failed-token.yaml](read-failed-token.yaml)   | A sample token in an error                                                |
| [set-body.yaml](set-body.yaml)                     | A new text for a pull request                                             |
| [comments.yaml](comments.yaml)                     | A comment, a comment on a line, and a note GitLab wrote itself            |
| [checks.yaml](checks.yaml)                         | One check in each state                                                   |
| [no-checks.yaml](no-checks.yaml)                   | A pull request with no checks                                             |
| [check-log.yaml](check-log.yaml)                   | The log of a failed job, with colors and a section mark                   |
| [yours.yaml](yours.yaml)                           | Your open pull requests                                                   |
| [issues.yaml](issues.yaml)                         | A search in the open issues                                               |
| [issue.yaml](issue.yaml)                           | One closed issue                                                          |
