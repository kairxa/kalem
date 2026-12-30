// Kalem's PDF template (M5a, contract § Compile › Writers). Fixed: the book arrives as
// JSON data from Kalem's own World (`/book.json`), so no user text is ever Typst source.
#let book = json("/book.json")
#let cfg = book.cfg

#set document(title: book.title, author: if book.author == none { () } else { book.author }, date: none)
#set text(
  font: cfg.fonts,
  size: cfg.size * 1pt,
  lang: cfg.lang,
  hyphenate: true,
)
#set smartquote(enabled: false)
#set par(
  justify: true,
  leading: 0.62em,
  first-line-indent: if cfg.book { 1.4em } else { 0pt },
  spacing: if cfg.book { 0.62em } else { 1.1em },
)
#show raw: set text(font: cfg.mono)
#set heading(numbering: none)
#show heading: it => {
  if it.level <= cfg.chapter_level {
    let size = if it.level < cfg.chapter_level { 1.9em } else { 1.5em }
    block(width: 100%, above: 4em, below: 2.5em, align(center, text(size: size, weight: "regular", it.body)))
  } else {
    block(above: 1.4em, below: 0.9em, sticky: true, text(weight: "bold", it.body))
  }
}

// a page that opens a part or a chapter: no running head
#let is-opening() = {
  let p = here().page()
  query(<kalem-open>).any(m => m.location().page() == p)
}

#let running-head() = {
  if is-opening() { return none }
  let p = here().page()
  if calc.even(p) {
    align(center, text(size: 0.85em, smallcaps(book.title)))
  } else {
    let before = query(selector(<kalem-chapter>).before(here()))
    if before.len() > 0 and before.last().value != none {
      align(center, text(size: 0.85em, emph(before.last().value)))
    }
  }
}

#set page(
  width: cfg.width * 1mm,
  height: cfg.height * 1mm,
  margin: (top: cfg.top * 1mm, bottom: cfg.bottom * 1mm, x: cfg.x * 1mm),
  header: if cfg.running_heads { context running-head() } else { none },
  footer: if cfg.page_numbers { context align(center, text(size: 0.85em, counter(page).display())) } else { none },
)

#let scene-break() = block(width: 100%, above: 1.2em, below: 1.2em, align(center, cfg.scene_break))

#let ruby-max-w = (cfg.width - 2 * cfg.x) * 1mm * 0.6

#let render-ruby(base, reading) = context {
  let b = text(top-edge: "ascender", bottom-edge: "baseline", base)
  let r = text(size: 0.48em, top-edge: "ascender", bottom-edge: "baseline", reading)
  let w = calc.max(measure(b).width, measure(r).width)
  if w > ruby-max-w {
    [#base (#reading)]
  } else {
    box(baseline: 0pt, inset: (top: 0.58em), width: w, {
      place(top + center, dy: -0.56em, r)
      align(center, b)
    })
  }
}

#let render(n) = {
  if type(n) == array {
    for x in n { render(x) }
  } else if n.t == "text" {
    n.v
  } else if n.t == "ruby" {
    render-ruby(n.base, n.reading)
  } else if n.t == "emph" {
    emph[#render(n.c)]
  } else if n.t == "strong" {
    strong[#render(n.c)]
  } else if n.t == "strike" {
    strike[#render(n.c)]
  } else if n.t == "ins" {
    underline(offset: 0.18em, stroke: 0.04em)[#render(n.c)]
  } else if n.t == "del" {
    strike(stroke: 0.06em)[#render(n.c)]
  } else if n.t == "comment" {
    render(n.c)
  } else if n.t == "code" {
    raw(n.v)
  } else if n.t == "link" {
    if n.url == "" { render(n.c) } else { link(n.url)[#render(n.c)] }
  } else if n.t == "br" {
    linebreak()
  } else if n.t == "note" {
    let name = "kalem-fn-" + str(n.n)
    if n.first {
      [#footnote[#render(book.notes.at(str(n.n)))]#label(name)]
    } else {
      footnote(label(name))
    }
  } else if n.t == "para" {
    par[#render(n.c)]
  } else if n.t == "heading" {
    heading(level: n.level)[#render(n.c)]
  } else if n.t == "quote" {
    quote(block: true)[#render(n.c)]
  } else if n.t == "list" {
    if n.ordered {
      enum(start: n.start, ..n.items.map(i => [#render(i)]))
    } else {
      list(..n.items.map(i => [#render(i)]))
    }
  } else if n.t == "code_block" {
    raw(n.v, block: true)
  } else if n.t == "scene_break" {
    scene-break()
  } else if n.t == "image" {
    // M5b: the bytes come from Kalem's World; width by the size rule, caption under
    block(width: 100%, above: 1.4em, below: 1.4em, breakable: false, align(center, {
      image(n.file, width: n.width_pt * 1pt)
      if n.alt != "" {
        block(above: 0.6em, text(size: 0.9em, style: "italic", n.alt))
      }
    }))
  }
}

#let chapter(c) = {
  pagebreak(weak: true)
  [#metadata(c.title)<kalem-chapter>]
  [#metadata(none)<kalem-open>]
  if c.title != none { heading(level: cfg.chapter_level, c.title) } else { v(3em) }
  for (i, s) in c.scenes.enumerate() {
    if i > 0 { scene-break() }
    render(s.blocks)
  }
}

#if book.title_page {
  page(header: none, footer: none)[
    #v(1fr)
    #align(center, text(size: 2.2em, book.title))
    #if book.author != none {
      v(1.2em)
      align(center, text(size: 1.3em, book.author))
    }
    #v(2fr)
  ]
}

#for d in book.divisions {
  if d.t == "part" {
    pagebreak(weak: true)
    [#metadata(none)<kalem-open>]
    heading(level: 1, d.title)
    for c in d.chapters { chapter(c) }
  } else {
    chapter(d)
  }
}
