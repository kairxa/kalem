# Kalem's Markdown dialect

The files are CommonMark + GFM (strikethrough, autolinks; tables off in Compile, pipes stay text). On top of that Kalem reads and writes **CriticMarkup** and **footnotes** (M6a). This file is normative: the editor's Lezer extensions (`src/lib/editor/dialect/`), the Rust scanner (`core::critic`, plus comrak for footnotes), and the mock all follow it, and the shared corpus `src-tauri/tests/fixtures/dialect/corpus.json` pins every rule below (ARCHITECTURE §5, §12 M6a #1–#2). Change a rule only together with the corpus and both parsers.

## CriticMarkup

| Form | Kind | Meaning |
|---|---|---|
| `{++new++}` | insert | suggested insertion |
| `{--old--}` | delete | suggested deletion |
| `{~~old~>new~~}` | substitute | suggested replacement |
| `{==text==}` | highlight | highlighted text (a comment's anchor) |
| `{>>note<<}` | comment | a comment |

**Where it is read.** Only in the inline content of a paragraph or a heading (also inside quotes, list items, and footnote definitions), and in each cell of a GFM table on its own (the editor parses tables; a span never crosses a cell's `|`; Compile prints a table's lines as text). Never inside inline code, fenced or indented code, HTML blocks, inline HTML (comments `<!-- -->`, tags with their attributes, `<?…?>`, `<!…>`), autolinks (`<scheme:…>`, `<a@b.c>`, and GFM's bare `www.…`, `http(s)://…`, and email links), a link's or image's destination and title (`[text](dest "title")`; the link text is read) or reference label (`[text][label]`), or after a backslash (`\{` is a plain brace). These are the places the editor's parser takes before it ever sees a `{`; a bracket or angle bracket that doesn't make one of them is text.

**Matching.** Scanning left to right, an opener (`{++`, `{--`, `{~~`, `{==`, `{>>`) that isn't inside one of the places above ends at the **first** closer of its own kind (`++}`, `--}`, `~~}`, `==}`, `<<}`) later in the same block, found in the raw text (a closer inside backticks counts). So:
- **no nesting:** inside a span, other openers are plain text (`{++a {--b--} c++}` is one insertion whose text is `a {--b--} c`);
- a span may cross a soft line break (also `> ` quote lines) but **never a blank line** or the end of its block (a heading ends at its line);
- an opener with no closer is plain text, and scanning goes on from the next character;
- a substitution must contain `~>` (the first one splits old from new: `{~~a~>b~>c~~}` is `a` → `b~>c`); `{~~old~~}` is plain text;
- empty spans are spans (`{++++}`, `{>><<}`).
- code spans are matched as CommonMark matches them, within the block: a run of backticks opens one that closes at the next run of the same length (an unmatched run is text); an inline `<!--` ends at the first `-->` in the block (an unclosed one is text, and so is one whose `-->` lies past a blank line, over a span: it never swallows the span). Scanning skips both whole, so an opener inside them is never one (but a closer inside them still closes an opener before them, as above).

**Inside a span.** The text of an insertion, a deletion, a highlight, and both sides of a substitution is ordinary inline Markdown (emphasis, links, code, footnote references). A comment's text is plain: nothing in it is parsed (a `[^1]` in a comment is not a reference).

**Comments.** A comment directly after a highlight (`{==text==}{>>note<<}`, nothing between) is anchored to that text. A comment on its own (`{>>note<<}`, also after a highlight with a space between) is a **point comment** at its position. A highlight with no comment after it is just a highlight. For author-created comments, Kalem writes no author or date into the comment (plain CriticMarkup any tool reads). When importing Word (`.docx`) comments or returning them from editorial review, Kalem prefixes a non-empty author as `Author: text` (with replies separated by ` / `), collapses line breaks to single spaces, and escapes any literal `<<}` as `<< }` (CriticMarkup has no escape). A comment's text is always one line.

**Counting** (contract § Counting rules): insertions, highlights, and the new side of a substitution count; deletions, comments, and the old side don't. Everything that is not a span by the rules above is ordinary text and counts.

**Implementations.** Rust (`core::critic`) takes the block structure from comrak (CommonMark + footnotes) and scans each paragraph and heading's raw lines; the editor's Lezer extensions (`src/lib/editor/dialect/`) and the mock (`scanDialect`) give the same spans for every corpus case. Compile reserves the noncharacters U+FDD0–U+FDEF for its own marks: any in a scene is dropped from the output and not counted.

## Footnotes

- **Reference:** `[^label]`, the label made of letters, digits, `-`, and `_`. It is a footnote when the scene has a definition with that label; otherwise it is plain text (the editor shows it as an unresolved reference, Compile prints it as text). Never inside code or inside a comment.
- **Definition:** `[^label]: text` at the start of a line (up to 3 spaces), outside code. Its text runs to the end of its paragraph (soft line breaks continue it; a blank line ends it). Kalem writes one definition per paragraph, separated by blank lines. An imported footnote may go on in paragraphs indented by four spaces or a tab after a blank line (CommonMark/Pandoc; Compile reads them as the footnote's): the editor's definition is its first paragraph, its margin note shows that paragraph read-only, and deleting the footnote deletes the indented paragraphs with it.
- **Where Kalem puts them:** at the end of the scene. A new definition goes among the existing ones in display order (before the first whose number is higher, else after the last); a scene with none gets it after a blank line at the very end.
- **Labels are stable.** Insert footnote takes the next free number (the highest numeric label in the scene + 1; `1` in a scene with none). Kalem never renumbers labels on disk.
- **Numbers are computed.** A footnote's number is its place in the order of first references in the scene (the editor and the margin show it); Compile numbers book-wide the same way and gives each note the id `<scene id>-<label>` (contract § Compile).
- Deleting the last reference to a footnote deletes its definition in the same edit; deleting the footnote from its margin note deletes every reference and the definition. A **cut** remembers the definitions it took: pasting their references back (into a scene with no definition for that label) writes the definitions again in the same edit, in display order, so moving a sentence by cut and paste keeps its footnotes. Only the last cut is remembered.

## Furigana (ruby text)

- **Form:** `{base|reading}` — inline reading/gloss annotation for Japanese, Chinese, or stylized fiction terms.
- **Rules:** Single-line, non-nested. `base` is 1–32 Unicode scalar values; `reading` is 1–64 Unicode scalar values. Neither side may contain `{`, `}`, `|`, `\n`, `\r`, `\0`, or leading/trailing Unicode whitespace (`White_Space`). Never matches CriticMarkup openers (`{++`, `{--`, `{~~`, `{==`, `{>>`). Escape a literal brace as `\{base|reading}`.
- **Where it is read:** Same inline prose contexts as CriticMarkup (paragraphs, headings, quotes, list items, footnote definitions, link labels, and non-comment CriticMarkup spans). Never inside code spans, fenced/indented code, HTML blocks/tags/comments, autolinks, link/image destinations or titles, footnote labels, or CriticMarkup comments.
- **Formatting:** Inline emphasis wraps the whole span (`*{漢字|かんじ}*` or `**{Lentera|ランタン}**` when flanked by spaces or punctuation); never split emphasis markers inside `{base|reading}`. Because `{` and `}` are ASCII punctuation in CommonMark, `**{Lentera|ランタン}**nya` or `は**{漢字|かんじ}**を` cannot open/close emphasis directly against a letter — wrap the whole word (`**{Lentera|ランタン}nya**`) or add a space instead.
- **Counting, Codex, Find & Export:** Only `base` is counted in word/character counts and projected for Codex mentions and Search. Editorial DOCX round-trip marks paragraphs containing furigana as advisory-only so review never corrupts ruby spans. Compile reserves noncharacters `U+FDD4` and `U+FDD5` alongside CriticMarkup's `U+FDD0..=U+FDD2`.
