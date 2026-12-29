// name: Problem set
// about: Problems and solutions, with the course on every page.
// What changes from one list to the next.
#let course = "Linear Algebra"
#let sheet = "Problem set 1"
#let student = "Your Name"

#set document(title: sheet, author: student)
#set page(paper: "a4", margin: 2.5cm, header: [#course #h(1fr) #sheet #h(1fr) #student])
#set text(size: 11pt)
#set par(justify: true)

#let problems = counter("problem")
#let problem(body) = {
  problems.step()
  block(above: 1.6em)[*Problem #context problems.display().* #emph(body)]
}
#let solution(body) = block[_Solution._ #body #h(1fr) $square$]

#problem[
  Find the eigenvalues of $A = mat(2, 1; 1, 2)$.
]
#solution[
  The characteristic polynomial is $(2 - lambda)^2 - 1$, whose roots are $lambda = 1$ and
  $lambda = 3$.
]

#problem[
  Show that similar matrices have the same trace.
]
#solution[
  From $tr(X Y) = tr(Y X)$ it follows that $tr(P^(-1) A P) = tr(A P P^(-1)) = tr(A)$.
]
