//! Deterministic renderers. No user text is evaluated as markup.
use super::{Block::*, Book};
use std::fmt::Write;

fn escape(v: &str) -> String {
    v.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const CSS: &str = r#"
:root{color-scheme:light dark;--paper:#fbfaf5;--ink:#172e33;--accent:#a33414;--soft:#e8eee8;--line:#c9d3cb;--muted:#486267}
@media(prefers-color-scheme:dark){:root{--paper:#11242b;--ink:#f5f1e7;--accent:#ffa777;--soft:#1d363c;--line:#385157;--muted:#bad2ca}}
*{box-sizing:border-box}body{background:var(--paper);color:var(--ink);margin:0;font:17px/1.58 system-ui,sans-serif}
main{max-width:74rem;margin:auto;padding:clamp(1rem,4vw,3rem);display:grid;gap:2rem 5%;grid-template-columns:13rem minmax(0,1fr)}
header,footer{grid-column:1/-1;border-top:3px solid var(--accent);padding:1.2rem 0}
small,nav a,summary,caption,th,h2::before{font:600 .8rem/1.5 ui-monospace,monospace;letter-spacing:.04em}
small,h2::before,summary{color:var(--accent)}header small{text-transform:uppercase;letter-spacing:.18em}
h1,h2{font:500 clamp(2.1rem,6vw,4.75rem)/1.1 Georgia,serif;letter-spacing:-.04em;margin:.4em 0 .2em}
article{counter-reset:section}h2{counter-increment:section;font-size:clamp(1.85rem,4vw,2.75rem);scroll-margin:1rem;margin:2.4rem 0 1rem}
h2:first-child{margin-top:0}h2::before{content:counter(section,decimal-leading-zero);display:block;border-top:1px solid var(--line);padding-top:.7rem}
a{color:inherit;text-decoration-thickness:1px;text-underline-offset:.3em}nav{align-self:start;position:sticky;top:1rem}
nav a{display:block;text-decoration:none;padding:.65rem 0;border-top:1px solid var(--line)}
a:hover,a:focus-visible,nav a:hover{color:var(--accent)}p{max-width:70ch}details{border-block:1px solid var(--line);margin:1.5rem 0}
summary{cursor:pointer;padding:.9rem 0}summary span{float:right;color:var(--muted)}table{border-collapse:collapse;width:100%;font-size:.88rem}
td,th{text-align:left;vertical-align:top;padding:.6rem;border-block-start:1px solid var(--line);overflow-wrap:anywhere}
td{white-space:pre-wrap}td:first-child,code{font: .84rem/1.5 ui-monospace,monospace}tr:nth-child(even),th{background:var(--soft)}
caption{caption-side:bottom;text-align:left;padding:.7rem 0;color:var(--muted);font-weight:400}
.receipt{padding:1rem;background:var(--soft);overflow-wrap:anywhere}footer{border-width:1px}
@media(max-width:780px){main{display:block}nav{position:static;margin-bottom:2rem}nav a{display:inline-block;padding-right:.8rem}
td,th{padding:.38rem;font-size:.76rem}td:first-child{font-size:.72rem}footer{margin-top:2rem}}
@media print{main{display:block}nav,footer{display:none}tr{break-inside:avoid}}
"#;

pub(super) fn html(book: &Book) -> String {
    let title = escape(&book.title);
    let mut s = format!(
        r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>{title}</title><style>{CSS}</style></head>
<body id="top"><main><header><small>Stage A1 &nbsp; / &nbsp; Reference manual</small><h1>{title}</h1></header>
<nav aria-label="Contents">"#
    );
    for b in &book.blocks {
        if let Heading(name, id) = b {
            writeln!(s, r##"<a href="#{}">{}</a>"##, escape(id), escape(name)).unwrap()
        }
    }
    s.push_str("</nav><article>\n");
    for b in &book.blocks {
        match b{
        Heading(name,id)=>writeln!(s,r#"<h2 id="{}">{}</h2>"#,escape(id),escape(name)).unwrap(),
        Text(v)=>writeln!(s,"<p>{}</p>",escape(v)).unwrap(),
        Table(name,caption,cols,rows)=>{
            writeln!(s,"<details open><summary>{}<span>{} rows</span></summary><table>",escape(name),rows.len()).unwrap();
            if !caption.is_empty(){writeln!(s,"<caption>{}</caption>",escape(caption)).unwrap()}
            s.push_str("<thead><tr>");
            for col in cols{write!(s,r#"<th scope="col">{}</th>"#,escape(col)).unwrap()}
            s.push_str("</tr></thead><tbody>\n");
            for row in rows{
                s.push_str("<tr>");
                for cell in row{write!(s,"<td>{}</td>",escape(cell)).unwrap()}
                s.push_str("</tr>\n");
            }
            s.push_str("</tbody></table></details>\n");
        }
        Receipt(hex)=>writeln!(s,r#"<div class="receipt"><small>Journal graph · SHA-256</small><br><code>{hex}</code></div>"#).unwrap()
    }
    }
    s.push_str(
        "</article><footer><a href=\"#top\">Return to contents</a></footer></main></body></html>\n",
    );
    s
}

fn wrap(v: &str, max: usize) -> Vec<String> {
    let mut rows = Vec::new();
    let mut row = String::new();
    for line in v.lines() {
        for word in line.split_whitespace() {
            if !row.is_empty() && row.chars().count() + 1 + word.chars().count() > max {
                rows.push(std::mem::take(&mut row));
            }
            if !row.is_empty() {
                row.push(' ')
            }
            for c in word.chars() {
                if row.chars().count() >= max {
                    rows.push(std::mem::take(&mut row));
                }
                row.push(c)
            }
        }
        rows.push(std::mem::take(&mut row));
    }
    rows
}
pub(super) fn text(book: &Book) -> String {
    const WIDTH: usize = 84;
    let mut s = format!(
        "STAGE A1 / REFERENCE MANUAL\n{}\n{}\n",
        book.title,
        "=".repeat(WIDTH)
    );
    let mut number = 0;
    for b in &book.blocks {
        match b {
            Heading(name, _) => {
                number += 1;
                writeln!(s, "\n{number:02}  {name}\n{}", "-".repeat(WIDTH)).unwrap()
            }
            Text(v) => writeln!(s, "\n{}", wrap(v, WIDTH).join("\n")).unwrap(),
            Receipt(hex) => writeln!(s, "\nJournal graph / SHA-256\n{hex}").unwrap(),
            Table(name, caption, cols, rows) => {
                let mut caps = vec![0; cols.len()];
                let mut left = WIDTH;
                let n = caps.len();
                for (i, w) in caps.iter_mut().enumerate() {
                    let widest = std::iter::once(cols[i].chars().count())
                        .chain(rows.iter().map(|v| v[i].chars().count()))
                        .max()
                        .unwrap_or(1);
                    *w = widest
                        .min(if i + 1 == n {
                            left
                        } else {
                            (left / (n - i)).saturating_sub(2)
                        })
                        .max(1);
                    left = left.saturating_sub(*w + 2);
                }
                writeln!(s, "\n{name}\n").unwrap();
                for (j, r) in std::iter::once(cols).chain(rows.iter()).enumerate() {
                    let lines: Vec<_> = r.iter().zip(&caps).map(|(v, &max)| wrap(v, max)).collect();
                    for k in 0..lines.iter().map(Vec::len).max().unwrap_or_default() {
                        let mut line = String::new();
                        for (cell, &width) in lines.iter().zip(&caps) {
                            let value = cell.get(k).map(String::as_str).unwrap_or_default();
                            write!(line, "{value:width$}  ").unwrap()
                        }
                        writeln!(s, "{}", line.trim_end()).unwrap()
                    }
                    if j == 0 {
                        writeln!(s, "{}", "-".repeat(WIDTH)).unwrap()
                    }
                }
                if !caption.is_empty() {
                    writeln!(s, "\n{}", wrap(caption, WIDTH).join("\n")).unwrap()
                }
            }
        }
    }
    s
}

fn literal(s: &str) -> String {
    let mut dst = String::from("\"");
    let mut run = 0;
    for c in s.chars() {
        if c.is_whitespace() {
            run = 0
        }
        if run == 20 {
            dst.push('\u{200b}');
            run = 0
        }
        match c {
            '"' | '\\' => {
                dst.push('\\');
                dst.push(c)
            }
            '\n' => dst.push_str("\\n"),
            c if c.is_control() => dst.push(' '),
            c => dst.push(c),
        }
        run += 1;
    }
    dst.push('"');
    dst
}

pub(super) fn typ(book: &Book) -> String {
    let mut s = String::from(
        r##"#let ink = rgb("#17363a")
#let accent = rgb("#a33414")
#let tint = rgb("#e5edeb")
#set page(paper: "a4", margin: (x: 20mm, top: 22mm, bottom: 23mm),
  header: [#text(size: 8pt, fill: accent, weight: "bold")[a|Ω   /   REFERENCE MANUAL] #h(1fr) STAGE A1],
  footer: [#line(length: 100%, stroke: 0.5pt + accent)
  #text(size: 8pt)[AOManual   /   surface] #h(1fr) #context counter(page).display("01")])
#set text(font: ("Libertinus Serif", "DejaVu Sans Mono"), size: 11pt, fill: ink)
#set par(leading: 0.62em)
#set heading(numbering: "01")
#show heading: set text(fill: accent, size: 20pt)
"##,
    );
    writeln!(
        s,
        "#set document(title: {})\n#text(size: 32pt, weight: \"bold\", {})\n",
        literal(&book.title),
        literal(&book.title)
    )
    .unwrap();
    let mut first = true;
    for b in &book.blocks {
        match b{
        Heading(name,_)=>{
            if !first{s.push_str("#pagebreak(weak: true)\n")}
            first=false;
            writeln!(s,"#heading({})",literal(name)).unwrap()
        }
        Text(v)=>writeln!(s,"\n#text({})\n",literal(v)).unwrap(),
        Table(name,caption,cols,rows)=>{
            let widths=match cols.len(){2=>"(34%, 66%)".into(),3=>"(28%, 43%, 29%)".into(),4=>"(25%, 25%, 19%, 31%)".into(),n=>n.to_string()};
            writeln!(s,"#block(sticky: true)[#text(weight: \"bold\", {})]\n#{{\nset text(size: 9.5pt)\ntable(columns: {widths}, inset: 5pt, stroke: (x: none, y: 0.4pt + tint), fill: (_, y) => if y == 0 {{ink}} else if calc.even(y) {{tint}},\ntable.header(",literal(name)).unwrap();
            for col in cols{writeln!(s,"text(fill: white, weight: \"bold\", {}),",literal(col)).unwrap()}
            s.push_str("),\n");
            for row in rows{
                for cell in row{writeln!(s,"text({}),",literal(cell)).unwrap()}
            }
            s.push_str(")\n}\n");
            if !caption.is_empty(){writeln!(s,"#text(size: 9pt, style: \"italic\", {})\n",literal(caption)).unwrap()}
        }
        Receipt(hex)=>writeln!(s,"\n#block(fill: tint, inset: 8pt)[Journal graph / SHA-256 \\\n#text(font: \"DejaVu Sans Mono\", size: 8pt, \"{hex}\")]").unwrap()
    }
    }
    s
}
