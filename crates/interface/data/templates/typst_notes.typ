// name: Class notes
// about: Numbered definitions, theorems and proofs in colored boxes.
#set document(title: "Class notes", author: "Your name")
#set page(paper: "a4", margin: 2.5cm, numbering: "1")
#set text(font: "New Computer Modern", size: 11pt, lang: "en")
#set par(justify: true)
#set heading(numbering: "1.1")

#let numbers = counter("statement")
#let statement(kind, color) = (name, body) => {
  numbers.step()
  block(
    width: 100%,
    inset: 10pt,
    fill: color.lighten(88%),
    stroke: (left: 3pt + color),
  )[
    *#kind #context numbers.display()* (#name). #body
  ]
}
#let definition = statement("Definition", blue)
#let theorem = statement("Theorem", red)
#let proof(body) = block(width: 100%)[_Proof._ #body #h(1fr) $square$]

#align(center, text(18pt)[*Class notes*])
#align(center)[Subject, teacher and semester]

= First class

#definition("Limit")[
  We write $lim_(x -> a) f(x) = L$ when, for every $epsilon > 0$, there is a
  $delta > 0$ with $|f(x) - L| < epsilon$ whenever $0 < |x - a| < delta$.
]

#theorem("Uniqueness")[A function has at most one limit at a point.]

#proof[Suppose there are two, $L$ and $M$, and take $epsilon = |L - M| \/ 2$.]
