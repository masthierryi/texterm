// name: Slides
// about: Presentation in widescreen, without packages: one slide for each heading.
#let accent = rgb("#1f4e8c")
#set document(title: "Title of the talk", author: "Your name")
#set page(
  paper: "presentation-16-9",
  margin: (x: 2cm, top: 2.6cm, bottom: 1.6cm),
  footer: context align(right, text(12pt, gray, counter(page).display())),
)
#set text(font: "New Computer Modern", size: 22pt, lang: "en")
#set list(marker: text(accent)[▸])
#show heading: it => {
  pagebreak(weak: true)
  place(top, dy: -1.5cm, text(28pt, accent, it.body))
}

#page(margin: 2cm, footer: none, fill: accent)[
  #set text(white)
  #align(horizon)[
    #text(40pt)[*Title of the talk*] \
    #v(8pt)
    Your name \
    #text(16pt)[Conference, city and year]
  ]
]

= The question
- What is not known yet
- Why it matters

= The method
$ integral_0^infinity e^(-x^2) dif x = sqrt(pi) / 2 $

= The answer
#grid(
  columns: (1fr, 1fr),
  gutter: 1cm,
  [Text on one side], rect(width: 100%, height: 7cm, stroke: accent)[A figure],
)
