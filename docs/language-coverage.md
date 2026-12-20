# Language coverage in 0.9.41

The [Notepad++ v8.9.9.1 Language menu](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/Notepad_plus.rc) has 93 syntax entries after excluding normal text and user languages. The table maps them to 93 distinct modes in the 171-mode NotepadRR registry. Assembly, Caml, INI file and Shell use different display names. Tree means Tree-sitter. Lexical means local rules.

The registry test checks the engine and creates a highlighter for every row. It does not assert identical token boundaries or folding for every language.

| Reference | Mode | Engine |
| --- | --- | --- |
| ActionScript | actionscript | Syntect |
| Ada | ada | Syntect |
| ASN.1 | asn1 | Lexical |
| ASP | asp | Syntect |
| Assembly | asm | Syntect |
| AutoIt | autoit | Lexical |
| AviSynth | avs | Lexical |
| BaanC | baanc | Lexical |
| Batch | batch | Lexical |
| Blitzbasic | blitzbasic | Lexical |
| C | c | Tree |
| C# | csharp | Tree |
| C++ | cpp | Tree |
| Caml | ocaml | Syntect |
| CMake | cmake | Tree |
| COBOL | cobol | Lexical |
| CSound | csound | Lexical |
| CoffeeScript | coffeescript | Syntect |
| CSS | css | Tree |
| D | d | Syntect |
| Diff | diff | Tree |
| Erlang | erlang | Lexical |
| ErrorList | errorlist | Lexical |
| Escape Sequence (ANSI) | escseq | Lexical |
| ESCRIPT | escript | Lexical |
| Forth | forth | Lexical |
| Fortran (free form) | f90 | Syntect |
| Fortran (fixed form) | f77 | Syntect |
| Freebasic | freebasic | Lexical |
| GDScript | gdscript | Lexical |
| Go | go | Tree |
| Gui4Cli | gui4cli | Lexical |
| Haskell | haskell | Lexical |
| Hollywood | hollywood | Lexical |
| HTML | html | Tree |
| INI file | ini | Lexical |
| Inno Setup | inno | Lexical |
| Intel HEX | ihex | Lexical |
| Java | java | Tree |
| JavaScript | javascript | Tree |
| JSON | json | Tree |
| JSON5 | json5 | Lexical |
| JSP | jsp | Syntect |
| KIXtart | kix | Lexical |
| LISP | lisp | Syntect |
| LaTeX | latex | Lexical |
| Lua | lua | Tree |
| Makefile | make | Tree |
| Matlab | matlab | Syntect |
| Microsoft Transact-SQL | mssql | Lexical |
| MMIXAL | mmixal | Lexical |
| MS-DOS Style | nfo | Lexical |
| Nim | nim | Syntect |
| Nncrontab | nncrontab | Lexical |
| NSIS | nsis | Syntect |
| Objective-C | objc | Lexical |
| OScript | oscript | Lexical |
| Pascal | pascal | Lexical |
| Perl | perl | Lexical |
| PHP | php | Tree |
| PostScript | postscript | Lexical |
| PowerShell | powershell | Lexical |
| Properties | properties | Lexical |
| Purebasic | purebasic | Lexical |
| Python | python | Tree |
| R | r | Lexical |
| Raku | raku | Lexical |
| REBOL | rebol | Lexical |
| Registry | registry | Lexical |
| Resource file | rc | Lexical |
| Ruby | ruby | Tree |
| Rust | rust | Tree |
| SAS | sas | Lexical |
| Shell | bash | Tree |
| Scheme | scheme | Lexical |
| Smalltalk | smalltalk | Lexical |
| Spice | spice | Lexical |
| SQL | sql | Tree |
| Structured Text | stx | Lexical |
| Swift | swift | Tree |
| S-Record | srec | Lexical |
| TCL | tcl | Syntect |
| Tektronix extended HEX | tehex | Lexical |
| TeX | tex | Lexical |
| TOML | toml | Tree |
| txt2tags | txt2tags | Lexical |
| TypeScript | typescript | Tree |
| Verilog | verilog | Syntect |
| VHDL | vhdl | Lexical |
| Visual Basic | vb | Lexical |
| Visual Prolog | visualprolog | Lexical |
| XML | xml | Lexical |
| YAML | yaml | Tree |

## Multiline regression cases

The tests use synthetic declarations and compare token coverage in both built-in themes, the closing line of a block and the UTF-8 byte position of a visible declaration. Each sample has an extra declaration or closing marker in a comment.

| Mode | Failure or control | Check in build 61 |
| --- | --- | --- |
| Rust | Tree-sitter control with an extra brace in a block comment | The outer function folds through its real closing brace. Only the live declaration appears. |
| ActionScript | The brace scanner and line-based outline could read commented-out code | Both consume text with Syntect comment and string spans blanked. Whitespace preserves positions. |
| AutoIt | Local rules with mixed-case comment directives | A commented EndFunc cannot end the outer function. Clipped highlighting and declaration offsets are checked separately. |
| Python | An imported class range stopped at the first newline | Class expressions can span lines and recognize the end of the document. The method appears in the list. |
| Rust | An imported expression with a standalone match reset failed to compile | The search engine recognizes the reset even without a lookaround. A commented function stays hidden. |

Run the editor tests with `NRR_REFERENCE` set to a directory containing [python.xml](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/installer/functionList/python.xml), [rust.xml](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/installer/functionList/rust.xml) and [stylers.model.xml](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/v8.9.9.1/PowerEditor/src/stylers.model.xml) saved as `stylers.xml` to include the upstream import cases. Normal tests use self-contained examples.

These checks cover representative documents. The Syntect folding fallback is brace-based. Language-specific indentation, unusual delimiters, unsupported Boost expressions and fonts that vary within a line can still differ from the Windows editor.
