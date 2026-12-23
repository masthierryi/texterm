// name: Academic work (ABNT)
// about: Trabalho acadêmico com as margens, a capa e o sumário da ABNT, sem pacotes.
#let titulo = "Título do trabalho"
#let autor = "Seu nome"
#let instituicao = "Nome da universidade"
#let local = "Cidade"
#let ano = "2026"

#set document(title: titulo, author: autor)
#set page(paper: "a4", margin: (left: 3cm, top: 3cm, right: 2cm, bottom: 2cm))
// A fonte já vem com o Typst; a ABNT também aceita "Times New Roman" e "Arial".
#set text(font: "New Computer Modern", size: 12pt, lang: "pt", region: "BR")
#set par(justify: true, first-line-indent: (amount: 1.25cm, all: true), leading: 1em, spacing: 1em)
#set heading(numbering: "1.1")
#show heading: it => block(above: 1.5em, below: 1.5em, text(12pt, it))
#show heading.where(level: 1): it => pagebreak(weak: true) + upper(it)

#let capa(meio) = page(align(center)[
  #upper(strong(instituicao))
  #v(1fr)
  #upper(autor)
  #v(1fr)
  #upper(strong(titulo))
  #meio
  #v(2fr)
  #local \
  #ano
])

#capa[]
#capa[
  #v(2em)
  #align(right, block(width: 50%, align(left)[
    #set par(leading: 0.65em, first-line-indent: 0pt)
    Trabalho de conclusão de curso apresentado como requisito parcial para a
    conclusão do curso.

    Orientador: Nome do orientador
  ]))
]

#align(center)[*RESUMO*]
Escreva o resumo em um só parágrafo.

*Palavras-chave*: palavra. outra palavra.

#pagebreak()
#outline(title: align(center)[SUMÁRIO], indent: 0pt)

#set page(numbering: "1", number-align: top + right)

= Introdução
Apresente o tema e o objetivo @knuth1984texbook.

= Desenvolvimento
== Método

= Conclusão

#bibliography("references.bib", title: "Referências", style: "associacao-brasileira-de-normas-tecnicas")
