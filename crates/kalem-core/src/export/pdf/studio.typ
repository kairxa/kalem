#let book = json("/book.json")
#let cfg = book.cfg

#set document(title: book.title, author: if book.author == none { () } else { book.author }, date: none)
#set text(
  font: cfg.fonts,
  size: cfg.size * 1pt,
  lang: cfg.lang,
  hyphenate: true,
  top-edge: 0.72em,
  bottom-edge: -0.28em,
  costs: (
    widow: if cfg.widow_orphan { 100% } else { 0% },
    orphan: if cfg.widow_orphan { 100% } else { 0% },
  ),
)
#set smartquote(enabled: false)
#let lead = (cfg.leading_pct / 100.0 - 1.0) * 1em
#set par(
  justify: true,
  leading: lead,
  first-line-indent: if cfg.book { 1.4em } else { 0pt },
  spacing: if cfg.book { lead } else { lead + 0.55em },
)
#show raw: set text(font: cfg.mono)
#set heading(numbering: none)
#show heading: it => {
  if it.level <= cfg.chapter_level {
    let size = if it.level < cfg.chapter_level { 1.9em } else { 1.55em }
    let al = if cfg.chapter_align == "left" { left } else { center }
    block(width: 100%, above: 4em, below: 2.5em, sticky: true, align(al, text(size: size, weight: "regular", it.body)))
  } else {
    block(above: 1.4em, below: 0.9em, sticky: true, text(weight: "bold", it.body))
  }
}

#let is-opening() = {
  let p = here().page()
  query(<kalem-open>).any(m => m.location().page() == p)
}

#let is-blank-verso() = {
  let p = here().page()
  if is-opening() { return false }
  let opens = query(selector(<kalem-open>).before(here()))
  let ends = query(selector(<kalem-section-end>).before(here()))
  opens.len() == ends.len() and ends.len() > 0 and ends.last().location().page() < p
}

#let chapter-label() = {
  let before = query(selector(<kalem-chapter>).before(here()))
  if before.len() > 0 and before.last().value != none { before.last().value } else { "" }
}

#let running-head() = {
  if is-blank-verso() or is-opening() { return none }
  let p = here().page()
  let even = calc.even(p)
  let top-num = cfg.page_number_pos == "top_outer"
  let num = text(size: 0.85em, counter(page).display())
  let label-content = if cfg.header_style == "none" {
    none
  } else if cfg.header_style == "title_only" {
    text(size: 0.85em, smallcaps(book.title))
  } else if cfg.header_style == "author_and_title" {
    if even {
      if book.author != none { text(size: 0.85em, smallcaps(book.author)) } else { text(size: 0.85em, smallcaps(book.title)) }
    } else {
      text(size: 0.85em, emph(book.title))
    }
  } else {
    if even {
      text(size: 0.85em, smallcaps(book.title))
    } else {
      let ch = chapter-label()
      if ch != "" { text(size: 0.85em, emph(ch)) } else { none }
    }
  }
  if top-num {
    if even {
      grid(columns: (auto, 1fr), align: (left, right), num, label-content)
    } else {
      grid(columns: (1fr, auto), align: (left, right), label-content, num)
    }
  } else if label-content != none {
    align(center, label-content)
  } else {
    none
  }
}

#let page-footer() = {
  if is-blank-verso() { return none }
  let p = here().page()
  let even = calc.even(p)
  let num = text(size: 0.85em, counter(page).display())
  if cfg.page_number_pos == "bottom_center" {
    align(center, num)
  } else if cfg.page_number_pos == "bottom_outer" {
    align(if even { left } else { right }, num)
  } else if cfg.page_number_pos == "top_outer" and is-opening() {
    align(center, num)
  } else {
    none
  }
}

#set page(
  width: cfg.width * 1mm,
  height: cfg.height * 1mm,
  margin: if cfg.mirrored_margins {
    (inside: cfg.inside_mm * 1mm, outside: cfg.outside_mm * 1mm, top: cfg.top_mm * 1mm, bottom: cfg.bottom_mm * 1mm)
  } else {
    (x: cfg.outside_mm * 1mm, top: cfg.top_mm * 1mm, bottom: cfg.bottom_mm * 1mm)
  },
  header: context running-head(),
  footer: context page-footer(),
)

#let scene-break() = {
  if cfg.scene_break == "blank" {
    context {
      let y = here().position().y
      if y < (cfg.top_mm * 1mm + 2.2em) {
        block(width: 100%, above: 0.6em, below: 1.2em, align(center, "* * *"))
      } else {
        v(1.2em, weak: true)
      }
    }
  } else if cfg.scene_break == "rule" {
    block(width: 100%, above: 1.2em, below: 1.2em, align(center, line(length: 28mm, stroke: 0.4pt)))
  } else {
    block(width: 100%, above: 1.2em, below: 1.2em, align(center, cfg.scene_break_text))
  }
}

#let ruby-max-w = (cfg.width - (if cfg.mirrored_margins { cfg.inside_mm + cfg.outside_mm } else { 2 * cfg.outside_mm })) * 1mm * 0.6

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
  } else if n.t == "large_initial" {
    text(size: 2.2em, bottom-edge: "baseline", n.v)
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
    block(width: 100%, above: 1.4em, below: 1.4em, breakable: false, align(center, {
      image(n.file, width: n.width_pt * 1pt)
      if n.alt != "" {
        block(above: 0.6em, text(size: 0.9em, style: "italic", n.alt))
      }
    }))
  }
}

#let chapter-break() = {
  if cfg.chapter_start == "recto" {
    pagebreak(weak: true, to: "odd")
  } else {
    pagebreak(weak: true)
  }
}

#let chapter(c) = {
  chapter-break()
  [#metadata(c.title)<kalem-chapter>]
  [#metadata(none)<kalem-open>]
  if c.title != none { heading(level: cfg.chapter_level, c.title) } else { v(3em) }
  for (i, s) in c.scenes.enumerate() {
    if i > 0 { scene-break() }
    render(s.blocks)
  }
  [#metadata(none)<kalem-section-end>]
}

#if book.title_page {
  page(header: none, footer: none)[
    #metadata(none)<kalem-open>
    #v(1fr)
    #align(center, text(size: 2.2em, book.title))
    #if book.author != none {
      v(1.2em)
      align(center, text(size: 1.3em, book.author))
    }
    #v(2fr)
    #metadata(none)<kalem-section-end>
  ]
}

#for d in book.divisions {
  if d.t == "part" {
    chapter-break()
    [#metadata(none)<kalem-open>]
    heading(level: 1, d.title)
    [#metadata(none)<kalem-section-end>]
    for c in d.chapters { chapter(c) }
  } else {
    chapter(d)
  }
}
