// name: Article
// about: Short paper with abstract, sections, a numbered equation and references.
#set document(title: "Title of the article", author: "Your name")
#set page(paper: "a4", margin: 2.5cm, numbering: "1")
#set text(font: "New Computer Modern", size: 11pt, lang: "en")
#set par(justify: true)
#set heading(numbering: "1.1")
#set math.equation(numbering: "(1)")

#align(center)[
  #text(17pt)[Title of the article] \
  #v(4pt)
  Your name \
  #datetime.today().display("[month repr:long] [day], [year]")
]

#align(center, block(width: 85%)[
  *Abstract* \
  #align(left)[One paragraph with the question, the method and the answer.]
])

= Introduction
Say what the problem is and why it matters @knuth1984texbook.

= Method
$ E = m c^2 $ <eq:first>

= Results
@eq:first is only an example.

#figure(
  table(
    columns: 3,
    stroke: none,
    table.hline(),
    table.header([*Sample*], [*Measured*], [*Error*]),
    table.hline(stroke: 0.5pt),
    [A], [3.12], [0.02],
    [B], [2.98], [0.04],
    table.hline(),
  ),
  caption: [What was measured.],
) <tab:results>

= Conclusion

#bibliography("references.bib")
