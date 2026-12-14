# Making a Kalem theme

A Kalem theme is a small JSON file of **colours for a fixed list of names** (the *tokens*).
It is data, never CSS: Kalem reads each value, checks it, and writes its own copy of it.
Anything Kalem doesn't recognise is ignored, so a theme can never change the layout, load a
picture, or reach the network. The list only grows; a name never changes meaning, so a theme
made today keeps working.

The two Utsuwa themes double as templates: copy
[`src/lib/themes/builtin/utsuwa-dark.json`](../src/lib/themes/builtin/utsuwa-dark.json) or
[`utsuwa-light.json`](../src/lib/themes/builtin/utsuwa-light.json), give it your own `id` and
name, and change the colours.

## Where theme files go

Settings › Appearance › **Add theme…** copies a `.json` file into the themes folder of this
computer (the folder is shown under the button). You can also put files there yourself; the
list is read when Kalem starts and each time Settings opens.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\ink.kalem\themes` |
| macOS | `~/Library/Application Support/ink.kalem/themes` |
| Linux | `~/.config/ink.kalem/themes` |

Themes are per computer: they are not part of a project and are not synced.

Kalem never deletes a theme file. **Remove** (the × beside a theme added on this computer)
asks first, naming the file, then moves it into the `removed` folder inside the themes folder
(an older file of the same name there is replaced); move it back to bring the theme back.
**Add theme…** over a *different* file of the same name (say, two downloads both called
`theme.json`) asks before replacing it, and the old file goes to `removed` too; adding the same
file again changes nothing. A file you edit in the themes folder by hand is the only copy, so
keep your working copy elsewhere if you like to experiment. Only regular files are read: a
link, a folder, or a special file (a pipe, a device) named `*.json` is ignored.

## The file

```json
{
  "kalem_theme": 1,
  "id": "moss",
  "name": { "en": "Moss", "id": "Lumut" },
  "base": "dark",
  "author": "Your name",
  "tokens": {
    "bg": "#12170f",
    "ink": "oklch(0.9 0.02 120)",
    "akari": "#e0b85c"
  }
}
```

| Key | What it is |
|---|---|
| `kalem_theme` | The format version: `1`. |
| `id` | Lowercase letters, digits and `-`, starting with a letter or digit, at most 40 characters (`^[a-z0-9][a-z0-9-]{0,39}$`). It can't be a built-in theme's id (`utsuwa-dark`, `utsuwa-light`, `paper`, `high-contrast`, `glass`) or `auto`, `system`, `dark`, `light`. |
| `name` | A string, or `{ "en": "…", "id": "…" }` (English and Indonesian; a missing one takes the other). At most 40 characters. |
| `base` | `dark` or `light`: the Utsuwa theme whose values fill in every token you leave out, and whether the window and the editor count as dark or light. |
| `author` | Optional; shown under the theme's name. |
| `tokens` | The colours (below). |
| `glass` | Optional: the frosted chrome of a Glass-style theme (below). |

The file must be UTF-8 (a byte-order mark is fine, so are Windows line ends) and at most
64 KB.

## Values

**Colours:**

- `#rgb`, `#rrggbb`, and `#rgba`, `#rrggbbaa` where a token allows see-through colours;
- `rgb(10 20 30)`, `rgb(10, 20, 30)`, `rgba(10, 20, 30, 0.5)`, `rgb(10 20 30 / 50%)`;
- `hsl(120 50% 40%)`, `hsl(120, 50%, 40%)`, `hsla(…)`, with an optional `/ alpha`;
- `oklch(0.62 0.1 70)` or `oklch(62% 0.1 70)`, with an optional `/ alpha` (space syntax only).

Numbers are plain decimals (no `1e2`). Not accepted: colour names (`red`, `transparent`),
`var()`, `calc()`, `url()`, `env()`, `color-mix()`, or anything else.

**Lengths:** `<number>px`, within the token's range (for example `2px`).

Kalem writes every value back in one canonical form (`#ABC` becomes `#aabbcc`,
`rgb(10,20,30)` becomes `rgb(10 20 30)`, `oklch(62% 0.1 70)` becomes `oklch(0.62 0.1 70)`).

## The tokens

*Required* tokens should be in every theme; a missing one takes the base Utsuwa value and
Settings shows a note. *Alpha* says whether the colour may be see-through. *Fallback*: `base`
means a missing value is the base Utsuwa theme's; `derived` means it is made from your own
colours (for example the selection is your `akari` at 26 %).

| Name | Kind | Required | Alpha | Fallback | Meaning |
|---|---|---|---|---|---|
| `bg` | color | yes | no | base | The page and the desk: the ground of every view. |
| `bg-rail` | color | yes | no | base | The title bar and the spine. |
| `bg-drawer` | color | yes | no | base | The Contents sheet. |
| `bg-raise` | color | yes | no | base | Cards, menus, sheets and popovers. |
| `bg-hover` | color | yes | no | base | Hovered and selected rows. |
| `line` | color | yes | no | base | Borders and rules. |
| `line-soft` | color | yes | no | base | Quiet dividers. |
| `ink` | color | yes | no | base | Prose and primary text. |
| `ink-2` | color | yes | no | base | Secondary text. |
| `ink-3` | color | yes | no | base | Labels and meta text. |
| `ink-dim` | color | yes | no | base | Focus mode: the paragraphs that recede (still readable). |
| `akari` | color | yes | no | base | Lantern: the caret, the open scene, progress; selection and focus ring by default. |
| `shu` | color | yes | no | base | Red pencil: comments, errors, conflicts. |
| `kaki` | color | yes | no | base | People (Codex). |
| `koke` | color | yes | no | base | Places (Codex), Done, insertions. |
| `ai` | color | yes | no | base | Draft, research, the Writing chart. |
| `fuji` | color | yes | no | base | Revised, collections, revision marks (rev-2 by default). |
| `kuchiba` | color | yes | no | base | Folders. |
| `nezumi` | color | yes | no | base | To Do, the trash, deletions. |
| `seiji` | color | no | no | base | Items (Codex): celadon. |
| `chart-ink` | color | no | no | base | The Writing chart bars (quieter than the prose). |
| `chart-neg` | color | no | no | base | The Writing chart: days with fewer words. |
| `close-hover` | color | no | no | base | The window close button on hover. |
| `shadow` | color | no | yes | base | The shadow under sheets and cards. |
| `glow` | color | no | yes | base | Lantern light pooled behind the text column. |
| `glow-focus` | color | no | yes | base | The same light in focus mode. |
| `glow-welcome` | color | no | yes | base | The same light on the Welcome screen. |
| `selection` | color | no | yes | derived | The selection wash (default: akari at 26 %). |
| `focus-ring` | color | no | yes | derived | The keyboard focus ring (default: akari at 85 %). |
| `ins-bg` | color | no | yes | derived | Compare: the wash under inserted text (default: koke at 16 %). |
| `ins-line` | color | no | no | derived | Compare: the underline of inserted text (default: koke). |
| `del-ink` | color | no | no | derived | Compare: deleted text (default: nezumi). |
| `rev-1` | color | no | no | derived | Revision marks: text added in rounds 1, 5, 9… (default: ai). |
| `rev-2` | color | no | no | derived | Revision marks: text added in rounds 2, 6, 10… (default: fuji). |
| `rev-3` | color | no | no | derived | Revision marks: text added in rounds 3, 7, 11… (default: kuchiba). |
| `rev-4` | color | no | no | derived | Revision marks: text added in rounds 4, 8, 12… (default: kaki). |
| `focus-ring-width` | length | no | no | base | The focus ring width in px. |

`focus-ring-width` takes 1 to 3 px (default 2 px). Both dark and light bases default
the focus ring to `akari` at 85 %, keeping ≥ 3:1 against raised surfaces.

The four `rev-*` colours (M6b) paint text added during a revision round, with a thin
underline of the same colour at 45 %. They must read at 4.5:1 on `bg`, and at 3:1 on the
selection wash and on the `ins-bg` wash (rule C11 of the contrast table).

Layout, type sizes and fonts are not themeable, and neither are the components' local
variables (`--c`, `--cx`, `--p`, `--d`, `--at`, `--depth`, `--head-top`, `--head-right`, `--side-w`, `--sheet-action-gap`, and the dithered glow's
`--glow-at`, `--glow-tint`, `--glow-stop`, `--grain`): a theme file can only set the
names in this table.

### The glass block

Used only by a theme that wants frosted chrome (like the built-in Glass), and only where the
system offers it (Windows 11 Mica, macOS vibrancy). The page itself always stays solid; the
title bar, the spine, the Contents sheet, menus, sheets, and toasts are frosted. Without a
window material the theme shows its solid colours and Settings says why.

| Name | Kind | Meaning |
|---|---|---|
| `bg-rail` | color (alpha 0.5–1) | Frosted title bar and spine. |
| `bg-drawer` | color (alpha 0.5–1) | Frosted Contents sheet. |
| `bg-raise` | color (alpha 0.5–1) | Frosted menus, sheets, popovers, and toasts. |
| `blur` | length, 0–48 px | The backdrop blur radius. |
| `edge` | color (alpha allowed) | The hairline edge of frosted surfaces. |

Keep the frosted grounds opaque enough for your inks to read over a white desktop as well
as a black one: the built-in themes keep `ink`, `ink-2`, `ink-3`, and `akari` at 4.5:1 or
better over both.

## Readability

Kalem checks `ink`, `ink-2`, and `ink-3` against `bg` and `bg-drawer` and notes any pair under
4.5:1 (the WCAG AA ratio for text). The built-in themes meet a longer list (the table in
`src/lib/themes/contrast-rules.ts`); it is a good guide for your own:

- `ink`, `ink-2`, `ink-3` at 4.5:1 or more on every ground (`bg`, `bg-rail`, `bg-drawer`,
  `bg-raise`, `bg-hover`), `ink-dim` on `bg` and `bg-drawer`;
- the inks (`akari` … `nezumi`, and `seiji` when a theme sets it) at 4.5:1 on `bg` and `bg-drawer` (they are used for
  small words: statuses, note kickers), and 3:1 against their own 15 % tint;
- `ink` at 4.5:1 on the selection and on each ink's 14 % wash;
- the focus ring at 3:1 against `bg` and `bg-raise`.

## How problems show

Settings › Appearance lists every theme file. A file with problems still works when it can:

- **Notes** (the theme works): an unknown key, a value Kalem can't use, a see-through colour
  where it isn't allowed, a missing required token, no name, an unknown `base` (dark is used)
  or `kalem_theme`, low contrast. The value in question is ignored; the base Utsuwa value
  shows instead. "Notes (n)" on the theme's card lists them. Keys are named as in the file:
  `bg`, `glass.blur`, or a top-level key.
- **Can't use this file**: larger than 64 KB, not UTF-8, not JSON, not a JSON object, a bad
  `id`, the id of a built-in theme, or an id another file already has (the first file by
  name wins). The card says why and can't be chosen.

Kalem never fetches anything for a theme: there is no network access, no images, and no
fonts from theme files.
