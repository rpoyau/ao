// Build from the repository root with typst compile --root . manual1/r08/return.typ
#let ink = rgb("#163046")
#let teal = rgb("#006e69")
#let quiet = rgb("#486272")
#let pale = rgb("#eef6f5")
#let rule = rgb("#b9cecf")
#let sans = ("Inter", "DejaVu Sans")
#let mono = ("DejaVu Sans Mono", "Liberation Mono")
#let label(body) = text(font: sans, size: 8.5pt, weight: "bold", tracking: 0.65pt, fill: teal, body)
#let title(body) = block(above: 0pt, below: 11pt)[#text(size: 27pt,weight: "bold",body)]
#let sub(body) = block(above: 17pt, below: 8pt)[#text(font:sans, size: 14pt, weight: "bold", fill: ink, body)]
#let strip(body) = block(width: 100%, inset: (left: 10pt, y: 2pt), stroke: (left: 2.4pt+teal))[
  #set text(font:sans, size: 10.6pt, fill:teal)
  #body
]
#let cell(body) = text(font:sans,size:9.2pt,weight:"semibold",fill:teal,body)
#let plate(code, size: 7.8pt) = block(width: 100%, inset: (x: 10pt, y: 9pt), fill: pale, radius: 4pt)[
  #set par(leading: 4pt)
  #show raw: set text(font: mono, size: size, fill: ink)
  #raw(code)
]
#set document(title: "Manual I · Which information does a return need?", author: "Reginald Poyau", date: datetime(year: 2026, month: 12, day: 18))
#set page(paper:"a4", margin: (x:18mm, top:23mm, bottom:22mm),
  header: [
    #label[AΩD   /   MANUAL I    ·    a|Ω] #h(1fr) #label[MAIN §4    ·    WORKED EXAMPLE]
    #v(1pt)
    #line(length:100%,stroke: 0.6pt+rule)
  ],
  footer: [
    #line(length:100%,stroke: 0.6pt+rule)
    #v(0pt)
    #set text(font:sans, size:8.5pt, fill:quiet)
    AΩD project  ·  Reginald Poyau #h(1fr) R08  ·  18 Dec 2026 #h(15pt) #context label(counter(page).display("01"))
  ])
#set text(font: "Libertinus Serif", size:12pt, fill:ink, lang:"en")
#set par(leading: 4.7pt, spacing: 9pt)
#show raw: set text(font:mono, size:9.3pt, fill:teal)

#title[Which information does a return need?]
#strip[Two parents give the same chance of reaching `0001`. Given that arrival, the chance of a fresh return is one in two for A and zero for B.]

#sub[From Null to a cut]
Start with zero axioms. Null names the unmarked baseline. With zero distinctions there are zero ordered pairs. No clock starts there.

Main §4 and Manual I declare the same preparation. Mount one `1:2:6` occurrence with a positive initial step on E1. Admit three vertices and read two overlapping windows.

#plate(read("../fields/closure.ao").trim(), size: 9pt)

Explore every continuation through cut 8. Count each prefix once across both windows. Follow two histories that agree at every vertex through cut 5.

#v(2pt)
#image("return.svg", width:100%, alt: "Both histories visit the same vertices. B certifies at cut 3, A at cut 5.")
#v(1pt)

At cut 3, both reach `0000`. B returns on `−1`. A takes `+1` and retains an opening. Both take the structural hinge at cut 4. Both then take `−1` to `0001`. *Only A certifies at cut 5.* Each coloured token records a fresh return. Neither is a bip.

#sub[Three children for each parent]
Write $x$ for `0000` and $y$ for `0001`. Dwell contributes $x$ and each sign on E1 contributes $y$. Sum the three letters into $G$ and the certified letters into $W$. Give each child equal mass.
#table(columns:(0.95fr,1.45fr,1.4fr,1.8fr), align:(left,center,center,center),
  stroke:(x,y)=>(bottom:0.5pt+rule),
  fill:(x,y)=>if y==0 {pale},
  inset:(x:8pt,y:6pt),
  cell[History], cell[Endpoint law\ $P=G slash 3$], cell[Arrival and return\ $Q=W slash 3$], cell[Return given arrival\ at `0001`],
  [*A*],[$display((x+2y)/3)$],[$display(y/3)$],[$display(1/2)$],
  [*B*],[$display((x+2y)/3)$],[$0$],[$0$],
)
Both parents have two children reaching `0001`. One of A’s two certifies. Its joint mass is $1/3$. Conditioning on the arrival gives $1/3 div 2/3 = 1/2$. Neither of B’s two certifies.

#pagebreak()
#title[Read the same relation twice]
#strip[The observer reads the carrier’s `tip` flag. The committed steps stay fixed.]

#sub[Find the pair]
Group by cut, visible vertex history, previous token, next token and destination. A group is mixed when it has at least one certified return and one other event. The first mixed group occurs at cut 5. Its two histories appear on the previous page.

#let source = read("return.ao").split("\n").map(s=>s.trim())
#let excerpt(first,last) = {
  let i = source.position(s=>s.starts-with(first))
  let j = source.position(s=>s.starts-with(last))
  assert(i != none and j != none and i <= j)
  source.slice(i,j+1).join("\n")
}
#plate(excerpt("relation groups =", "relation pair ="))

#sub[Collect the polynomials]
The same children supply both sums. For each destination the coefficient of $P$ is its share of all children. The coefficient of $Q$ counts only certified arrivals over the same denominator.
#plate(excerpt("relation marked =", "relation reads ="))

The program `manual1/r08/return.ao` also groups the children by destination. It checks both polynomials for 285 families and conditional probabilities for 513 occupied cells.

#table(columns:(1.5fr,2.1fr,1fr),align:(left,left,right),stroke:(x,y)=>(bottom:0.5pt+rule),
  fill:(x,y)=>if y==0 {pale}, inset:(x:8pt,y:6pt),
  cell[Question],cell[Held fixed at a given cut],cell[Groups split],
  [Next vertex law],[Current vertex],[13 of 14],
  [Next vertex law],[Current vertex and prior token],[0 of 41],
  [Fresh return],[Visible path, prior token and step],[66 of 235],
)
Each fraction counts groups where parents disagree, among groups with multiple parents. For this finite preparation and weighting, retaining the previous token suffices for the next vertex law. Even the full visible path can conceal whether a return occurred.

#sub[Replay from the repository root]
Set `ao` to the native executable. The first command performs the calculation. The replay also uses a POSIX shell, standard utilities and Node.js to check the receipts and draw the figure.
#plate(read("README.md").split("~~~sh\n").at(1).split("\n~~~").at(0),size:9pt)

*Vary the preparation.* Stop at cut 4 and the pair disappears. Cut 5 recovers it. Reverse the initial sign and the shared final token becomes `+1`. Admit `0010` and each parent has five children. A’s certified mass becomes $y/5$.

*Check the observer.* The replay compares Main with the isolated scene and follows both histories in a separate prefix export. Inverting the return bit in one expression fails the comparison.
