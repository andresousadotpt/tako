# Syntax themes

The built-in [syntax themes](../../../../../docs/tdds/0012-editor.md#syntax-themes), in Zed's theme format, and the code that reads them.

| File                                           | Themes                 | Colors from                                                                                                | License                                                 |
| ---------------------------------------------- | ---------------------- | ---------------------------------------------------------------------------------------------------------- | ------------------------------------------------------- |
| [tako.json](tako.json)                         | tako, light and dark   | tako                                                                                                       | [MIT](../../../../../LICENSE)                           |
| [github.json](github.json)                     | GitHub, light and dark | [Primer primitives 11.10.1](https://github.com/primer/primitives)                                          | MIT, Copyright (c) 2018 GitHub Inc.                     |
| [vs-code.json](vs-code.json)                   | Light+ and Dark+       | [VS Code's default themes](https://github.com/microsoft/vscode/tree/main/extensions/theme-defaults/themes) | MIT, Copyright (c) 2015 - present Microsoft Corporation |
| [catppuccin-mocha.json](catppuccin-mocha.json) | Catppuccin Mocha       | [Catppuccin for Zed](https://github.com/catppuccin/zed)                                                    | MIT, Copyright (c) 2021 Catppuccin                      |

tako changes three colors in `vs-code.json`, and leaves out the names that are too hard to read. [TDD 0012](../../../../../docs/tdds/0012-editor.md#syntax-themes) lists them.

| Code                                               | Job                                                                                      |
| -------------------------------------------------- | ---------------------------------------------------------------------------------------- |
| [mod.rs](mod.rs)                                   | Pick the theme for light and dark, and turn it into gpui-component's colors              |
| [built_in.rs](built_in.rs)                         | The themes in the table above                                                            |
| [yours.rs](yours.rs)                               | Read your files again. A broken file keeps its last good themes                          |
| [markdown.rs](markdown.rs)                         | Give the library tako's queries for Markdown                                             |
| [markdown.scm](markdown.scm)                       | The names for headings, lists, quotes, and blocks                                        |
| [markdown-inline.scm](markdown-inline.scm)         | The names for bold, italic, code, and links in a line                                    |
| [markdown-injections.scm](markdown-injections.scm) | Where the other languages start: in a line, a code block, HTML, and the header of a file |
| [more_names.rs](more_names.rs)                     | Add tako's queries for Rust and TypeScript before the library's                          |
| [rust.scm](rust.scm)                               | The names for numbers, `self`, the types in a `use` line, and a function in half a line  |
| [typescript.scm](typescript.scm)                   | The name of a function with no body, or in half a line                                   |
| [tests.rs](tests.rs)                               | The contrast of each built-in color, which theme shows, and the colors of Markdown       |

## MIT License

The colors from GitHub, Microsoft, and Catppuccin are under this license:

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
