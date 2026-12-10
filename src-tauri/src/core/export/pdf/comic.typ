#let data = json("/book.json")
#let cfg = data.cfg
#let labels = data.labels

#set page(
  width: cfg.width * 1mm,
  height: cfg.height * 1mm,
  margin: (top: 15mm, bottom: 15mm, x: 14mm),
  header: align(right, text(size: 8pt, fill: luma(110), data.title + " · " + data.meta_line)),
  footer: align(center, text(size: 8pt, fill: luma(110), context counter(page).display("1 / 1", both: true))),
)

#set text(font: cfg.fonts, size: 9.5pt, lang: cfg.lang)
#set par(leading: 0.55em, justify: false)

#let render-panel(panel, show-boxes) = {
  block(
    width: 100%,
    inset: 6pt,
    stroke: (left: 1.5pt + luma(180)),
    spacing: 5pt,
    {
      grid(
        columns: (1fr, auto),
        gutter: 6pt,
        text(weight: "bold", size: 8.5pt, fill: luma(70), panel.heading),
        if show-boxes {
          text(size: 8pt, fill: luma(100), labels.draw_letter)
        } else {
          []
        },
      )
      for ln in panel.lines {
        v(2pt)
        if ln.kind == "dialogue" or ln.kind == "caption" or ln.kind == "sfx" {
          if ln.prefix != none {
            text(weight: "bold", ln.prefix)
          }
          text(ln.text)
        } else {
          text(fill: luma(80), ln.text)
        }
      }
    },
  )
}

#let render-slot-card(slot) = {
  if slot.kind == "ghost" {
    box(
      width: 100%,
      stroke: (paint: luma(195), dash: "dashed", thickness: 0.7pt),
      radius: 3pt,
      inset: 14pt,
      align(center + horizon, text(size: 8.5pt, fill: luma(130), slot.label)),
    )
  } else {
    block(
      width: 100%,
      breakable: true,
      stroke: 0.7pt + luma(170),
      radius: 3pt,
      inset: 7pt,
      {
        grid(
          columns: (1fr, auto),
          gutter: 4pt,
          text(weight: "bold", size: 9pt, slot.heading),
          text(size: 7.5pt, fill: luma(100), slot.badge),
        )
        v(4pt)
        if slot.is_blank {
          align(center + horizon, pad(y: 28pt, text(size: 8.5pt, fill: luma(130), labels.blank_page)))
        } else if slot.rough_file != none {
          if slot.vb_w != none and slot.vb_h != none {
            layout(avail => {
              let max-h = 112mm
              let ratio = slot.vb_w / slot.vb_h
              let w = calc.min(avail.width, max-h * ratio)
              let h = w / ratio
              align(
                center,
                box(
                  width: w,
                  height: h,
                  fill: white,
                  {
                    if slot.underlay_file != none {
                      place(center + horizon, image(slot.underlay_file, width: w, height: h, fit: "contain"))
                      place(
                        top + left,
                        rect(
                          width: w,
                          height: h,
                          fill: luma(255).transparentize(slot.underlay_opacity * 1%),
                          stroke: none,
                        ),
                      )
                    }
                    place(top + left, image(slot.rough_file, width: w, height: h, fit: "contain"))
                  },
                ),
              )
            })
          } else {
            align(center, image(slot.rough_file, width: 100%, height: 112mm, fit: "contain"))
          }
          if slot.panels.len() > 0 {
            v(4pt)
            for p in slot.panels {
              text(size: 7.5pt, weight: "bold", fill: luma(90), p.heading + ": ")
              text(size: 7.5pt, p.summary)
              linebreak()
            }
          }
        } else {
          for p in slot.panels {
            render-panel(p, false)
          }
        }
      },
    )
  }
}

#align(left)[
  #text(size: 16pt, weight: "bold", data.title)
  #v(2pt)
  #text(size: 9pt, fill: luma(100), data.meta_line)
]
#v(8pt)
#line(length: 100%, stroke: 0.5pt + luma(190))
#v(6pt)

#if cfg.mode == "artist_script" {
  for blk in data.script_blocks {
    block(
      breakable: true,
      spacing: 10pt,
      {
        box(
          width: 100%,
          fill: luma(242),
          inset: (x: 7pt, y: 5pt),
          radius: 2pt,
          grid(
            columns: (1fr, auto),
            gutter: 6pt,
            text(weight: "bold", size: 10pt, blk.heading),
            text(size: 8pt, fill: luma(95), blk.badge),
          ),
        )
        v(4pt)
        if blk.is_blank {
          text(size: 9pt, fill: luma(120), labels.blank_page)
        } else {
          for p in blk.panels {
            render-panel(p, true)
          }
        }
      },
    )
  }
} else {
  for (idx, row) in data.rows.enumerate() {
    if idx > 0 {
      pagebreak()
    }
    if row.warning != none {
      block(
        width: 100%,
        fill: luma(246),
        stroke: 0.7pt + luma(140),
        inset: 6pt,
        radius: 2pt,
        text(size: 8.5pt, weight: "bold", row.warning),
      )
      v(6pt)
    }
    if row.slots.len() == 2 {
      set text(dir: ltr)
      grid(
        columns: (1fr, 1fr),
        gutter: 6mm,
        render-slot-card(row.slots.at(0)),
        render-slot-card(row.slots.at(1)),
      )
    } else if row.slots.len() == 1 {
      render-slot-card(row.slots.at(0))
    }
  }
}
