//! R03a pure topology declarations. This opt-in front end only returns proposals.
//! The live runtime accepts none of these types as a closure, beat or carrier.
//! All node references are backward indices in a flat arena. No walk, traversal
//! of a referenced scope, or multiplicity expansion is required to make a node.

use std::collections::{BTreeMap, BTreeSet};

pub type NodeId = usize;
pub type ScopeId = usize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    /// Named external carrier slot, with no inferred payload or return.
    Input,
    Counts {
        a: u64,
        b: u64,
        c: u64,
        enclosure: u64,
        yro: bool,
    },
    Support {
        p: u64,
        q: u64,
        enclosure: u64,
        yro: bool,
    },
    /// Enclosure map to an inner proposal. The binder owes an actual inner
    /// identity, its witness and the outer map. This edge awards no return.
    Inner {
        source: ScopeId,
        target: ScopeId,
        root: NodeId,
    },
    /// Each occurrence has a distinct (repeat node, ordinal) coordinate.
    Repeat {
        template: NodeId,
        count: u64,
    },
    /// Cyclic adjacency on the referenced repeat or chain. No cross-return is implied.
    Ring {
        repeat: NodeId,
        gates: u64,
    },
    Enclosure {
        root: NodeId,
        width: u64,
    },
    /// Fan-in to a single proposed outer centre, preserving all input slots.
    Fusion {
        inputs: Vec<NodeId>,
    },
    /// Ordered memberships with no implied molecular edges.
    Cut {
        sides: Vec<NodeId>,
    },
    /// (left, right, link order). Each centre keeps its own identity.
    Chain {
        links: Vec<(NodeId, NodeId, u8)>,
    },
    /// Coupling interfaces that leave the adjacent groups distinct.
    Bath {
        interfaces: Vec<(NodeId, NodeId)>,
    },
    /// Separate inner boundaries. No connecting channels are added.
    Union {
        regions: Vec<NodeId>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub name: String,
    pub spine: Vec<String>,
    pub window: (u64, u64),
    pub enclosures: BTreeMap<String, ScopeId>,
    pub groups: BTreeMap<String, NodeId>,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Topology {
    pub scopes: Vec<Scope>,
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub scope: ScopeId,
    pub stage: String,
    pub group: NodeId,
    pub sink: String,
}

#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    pub topology: Topology,
    pub reads: Vec<Read>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub line: usize,
    pub reason: &'static str,
}

type Checked<T> = Result<T, &'static str>;

// The seven R03a spellings are syntax for Appendix B supports. The alias has
// no independent identity or behavior in the proposal, still less in a cut.
fn named_support(name: &str) -> Option<Node> {
    let (p, q, enclosure) = match name {
        "Dimonhexon" => (1, 2, 6),
        "Tritriohexon" => (3, 3, 6),
        "Tetratriohexon" => (3, 4, 6),
        "Dimonocton" => (1, 2, 8),
        "Dimondecon" => (1, 2, 10),
        "Dimonnanyro" => (1, 2, 9),
        "Tritrioseptyro" => (3, 3, 7),
        _ => return None,
    };
    Some(Node::Support {
        p,
        q,
        enclosure,
        yro: enclosure % 2 == 1,
    })
}

fn identifier(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes().all(|b| b.is_ascii_alphanumeric())
        && !matches!(
            s,
            "if" | "else"
                | "for"
                | "while"
                | "rule"
                | "yield"
                | "let"
                | "main"
                | "observe"
                | "substrate"
                | "pure"
                | "scope"
                | "enclose"
                | "as"
                | "group"
                | "input"
                | "at"
                | "over"
        )
}

// Only the expression and header tokens of the pure subset are recognized.
// Unknown bytes, assignment effects, comments and free unary signs fail closed.
struct Line<'a> {
    tokens: Vec<&'a str>,
    pos: usize,
}

impl<'a> Line<'a> {
    fn scan(mut rest: &'a str) -> Checked<Self> {
        let mut tokens = Vec::new();
        while !rest.is_empty() {
            let first = rest.as_bytes()[0];
            if first == b' ' {
                rest = rest.trim_start_matches(' ');
                continue;
            }
            let len = if first.is_ascii_alphabetic() {
                rest.bytes()
                    .take_while(|b| b.is_ascii_alphanumeric())
                    .count()
            } else if first.is_ascii_digit() {
                let n = rest.bytes().take_while(u8::is_ascii_digit).count();
                if rest[n..].starts_with("_8") {
                    n + 2
                } else {
                    n
                }
            } else {
                [
                    "_yro", "==_link", "===", "++", "||", "|-", "|−", "--", "=>", "⊢", "⇒", "∥",
                    "—", "∶", "(", ")", "]", ",", ":", ";", "^", ".", "=", "|", "~",
                ]
                .iter()
                .find(|op| rest.starts_with(**op))
                .ok_or("unsupported token in topology proposal")?
                .len()
            };
            let (word, tail) = rest.split_at(len);
            tokens.push(match word {
                "⊢" | "|−" => "|-",
                "⇒" => "=>",
                "∥" => "||",
                "—" => "--",
                "∶" => ":",
                other => other,
            });
            rest = tail;
        }
        Ok(Self { tokens, pos: 0 })
    }
    fn peek(&self) -> &'a str {
        self.tokens.get(self.pos).copied().unwrap_or("")
    }
    fn take(&mut self) -> Checked<&'a str> {
        let next = self.peek();
        if next.is_empty() {
            return Err("incomplete statement");
        }
        self.pos += 1;
        Ok(next)
    }
    fn eat(&mut self, s: &str) -> bool {
        if self.peek() == s {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn need(&mut self, s: &str) -> Checked<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err("missing delimiter or keyword")
        }
    }
    fn finish(&self) -> Checked<()> {
        if self.peek().is_empty() {
            Ok(())
        } else {
            Err("trailing tokens")
        }
    }
    fn id(&mut self) -> Checked<String> {
        let s = self.take()?;
        if !identifier(s) {
            return Err("identifier required");
        }
        Ok(s.to_owned())
    }
    fn uint(&mut self) -> Checked<u64> {
        let s = self.take()?;
        if s.len() > 1 && s.starts_with('0') {
            return Err("noncanonical unsigned count");
        }
        s.parse().map_err(|_| "unsigned 64-bit count required")
    }
    fn coordinate(&mut self) -> Checked<String> {
        let label = if let Some(s) = self.peek().strip_suffix("_8") {
            if s.len() < 2 || s.bytes().any(|b| b > b'7') {
                return Err("invalid octal address");
            }
            self.take()?.to_owned()
        } else if self
            .peek()
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_digit)
        {
            self.uint()?.to_string()
        } else {
            self.id()?
        };
        Ok(label)
    }
    fn nonzero(&mut self) -> Checked<u64> {
        let n = self.uint()?;
        if n == 0 {
            Err("positive count required")
        } else {
            Ok(n)
        }
    }
    fn width(&mut self) -> Checked<(u64, bool)> {
        let n = self.nonzero()?;
        let yro = self.eat("yro") || self.eat("_yro");
        if yro && n % 2 == 0 {
            return Err("yro requires an odd qualifier");
        }
        Ok((n, yro))
    }
    fn literal(&mut self) -> Checked<Node> {
        let a = self.uint()?;
        if self.eat(":") {
            let q = self.nonzero()?;
            if a == 0 {
                return Err("positive support parameters required");
            }
            self.need(":")?;
            let (enclosure, yro) = self.width()?;
            return Ok(Node::Support {
                p: a,
                q,
                enclosure,
                yro,
            });
        }
        let mut b = 0;
        if self.eat(";") {
            b = self.uint()?;
            if self.eat(";") {
                let c = self.uint()?;
                self.need(":")?;
                let (enclosure, yro) = self.width()?;
                if enclosure % 2 == 1 && !yro {
                    return Err("odd count enclosure needs yro");
                }
                return Ok(Node::Counts {
                    a,
                    b,
                    c,
                    enclosure,
                    yro,
                });
            }
        }
        if a == 0 {
            return Err("zero needs the full count form");
        }
        Ok(Node::Counts {
            a,
            b,
            c: a,
            enclosure: ground(a),
            yro: false,
        })
    }
}

// Least m with m(m+1) >= a+6. The search interval covers all positive u64.
fn ground(a: u64) -> u64 {
    let (mut lo, mut hi) = (3u64, 1u64 << 32);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if u128::from(mid) * u128::from(mid + 1) >= u128::from(a) + 6 {
            hi = mid
        } else {
            lo = mid + 1
        }
    }
    2 * lo
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    Fuse,
    Cut,
    Link(u8),
    Bath,
    Union,
}
impl Edge {
    fn parse(s: &str) -> Checked<Self> {
        match s {
            "++" => Ok(Self::Fuse),
            "|" => Ok(Self::Cut),
            "--" => Ok(Self::Link(1)),
            "==_link" => Ok(Self::Link(2)),
            "===" => Ok(Self::Link(3)),
            "~" => Ok(Self::Bath),
            "||" => Ok(Self::Union),
            _ => Err("expected a relation"),
        }
    }
    fn precedence(self) -> u8 {
        match self {
            Self::Fuse => 5,
            Self::Cut => 4,
            Self::Link(_) => 3,
            Self::Bath => 2,
            Self::Union => 1,
        }
    }
}

fn add(nodes: &mut Vec<Node>, node: Node) -> NodeId {
    let id = nodes.len();
    nodes.push(node);
    id
}

// Each run is reduced together so a chain preserves its common middle site.
// Parentheses use a separate value stack. Nesting does not consume Rust frames.
#[derive(Default)]
struct Expression {
    values: Vec<NodeId>,
    edges: Vec<Edge>,
}
impl Expression {
    fn reduce(&mut self, nodes: &mut Vec<Node>, threshold: u8) -> Checked<()> {
        while let Some(&edge) = self.edges.last() {
            let prec = edge.precedence();
            if prec <= threshold {
                break;
            }
            let n = self
                .edges
                .iter()
                .rev()
                .take_while(|e| e.precedence() == prec)
                .count();
            let start = self.edges.len() - n;
            let ops = self.edges.split_off(start);
            let ids = self.values.split_off(start);
            if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
                return Err("same bound slot twice, use distinct occurrences");
            }
            let node = match edge {
                Edge::Fuse => Node::Fusion { inputs: ids },
                Edge::Cut => Node::Cut { sides: ids },
                Edge::Link(_) => {
                    let mut links = Vec::new();
                    for (pair, op) in ids.windows(2).zip(ops) {
                        let Edge::Link(order) = op else {
                            return Err("inconsistent link order");
                        };
                        links.push((pair[0], pair[1], order));
                    }
                    Node::Chain { links }
                }
                Edge::Bath => Node::Bath {
                    interfaces: ids.windows(2).map(|p| (p[0], p[1])).collect(),
                },
                Edge::Union => Node::Union { regions: ids },
            };
            self.values.push(add(nodes, node));
        }
        Ok(())
    }
    fn finish(mut self, nodes: &mut Vec<Node>) -> Checked<NodeId> {
        self.reduce(nodes, 0)?;
        self.values.pop().ok_or("missing expression")
    }
}

#[derive(Default)]
struct Compiler {
    plan: Proposal,
    names: BTreeMap<String, ScopeId>,
    // Only mappings into the current scope are re-used.
    mapped: BTreeMap<(ScopeId, NodeId), NodeId>,
    sinks: BTreeSet<String>,
    stage: Option<String>,
    prior_reads: usize,

    stage_indent: Option<usize>,
}

impl Compiler {
    fn scope(&self) -> Checked<&Scope> {
        self.plan.topology.scopes.last().ok_or("missing scope")
    }
    fn active(&self) -> Checked<ScopeId> {
        self.plan
            .topology
            .scopes
            .len()
            .checked_sub(1)
            .ok_or("missing scope")
    }
    fn fresh(&self, name: &str) -> Checked<()> {
        let b = self.scope()?;
        if name == b.name
            || named_support(name).is_some()
            || b.enclosures.contains_key(name)
            || b.groups.contains_key(name)
            || self.sinks.contains(name)
        {
            return Err("duplicate local binding");
        }
        Ok(())
    }
    fn complete_stage(&self) -> Checked<()> {
        if self.stage.is_none() || self.prior_reads == self.plan.reads.len() {
            return Err("at least one passive read per stage required");
        }
        Ok(())
    }
    fn header(&mut self, line: &mut Line<'_>) -> Checked<()> {
        if !self.plan.topology.scopes.is_empty() {
            self.complete_stage()?;
        }
        line.need("scope")?;
        let name = line.id()?;
        let id = self.plan.topology.scopes.len();
        if self.names.insert(name.clone(), id).is_some() {
            return Err("duplicate scope");
        }
        line.need("at")?;
        let mut spine = Vec::new();
        loop {
            spine.push(line.coordinate()?);
            if !line.eat("|-") {
                break;
            }
        }
        line.need("over")?;
        line.need("(")?;
        let u = line.uint()?;
        line.need(",")?;
        let v = line.uint()?;
        if u >= v {
            return Err("nonempty window required");
        }
        line.need("]")?;
        line.need(":")?;
        line.finish()?;
        self.plan.topology.scopes.push(Scope {
            name,
            spine,
            window: (u, v),
            enclosures: BTreeMap::new(),
            groups: BTreeMap::new(),
        });
        self.mapped.clear();
        self.sinks.clear();
        self.stage = None;

        self.stage_indent = None;
        Ok(())
    }
    fn row(&mut self, indent: usize, line: &mut Line<'_>) -> Checked<()> {
        if indent == 0 {
            return self.header(line);
        }
        let target = self.active()?;
        if !matches!(indent, 4 | 8) {
            return Err("expected four or eight spaces");
        }
        let body = 4;
        if indent > body {
            let stage = self.stage.clone().ok_or("read outside stage")?;
            if *self.stage_indent.get_or_insert(indent) != indent {
                return Err("inconsistent stage indentation");
            }
            let read_name = line.id()?;
            if self.sinks.contains(&read_name) {
                return Err("observer backflow");
            }
            let group = *self
                .scope()?
                .groups
                .get(&read_name)
                .ok_or("observe requires a local group")?;
            line.need("=>")?;
            line.need("observe")?;
            let sink = line.id()?;
            line.finish()?;
            self.fresh(&sink)?;
            self.sinks.insert(sink.clone());
            self.plan.reads.push(Read {
                scope: target,
                stage,
                group,
                sink,
            });
            return Ok(());
        }
        if indent != body {
            return Err("inconsistent scope indentation");
        }
        if line.eat("at") {
            if self.stage.is_some() {
                self.complete_stage()?
            }
            if self.scope()?.groups.is_empty() {
                return Err("missing group");
            }
            self.stage = Some(line.id()?);
            self.stage_indent = None;
            self.prior_reads = self.plan.reads.len();
            line.need(":")?;
            return line.finish();
        }
        if self.stage.is_some() {
            return Err("declarations must precede reads");
        }
        if line.eat("enclose") {
            loop {
                let source = *self
                    .names
                    .get(&line.id()?)
                    .ok_or("enclose needs an earlier scope")?;
                line.need("as")?;
                let alias = line.id()?;
                self.fresh(&alias)?;
                if self.scope()?.enclosures.values().any(|v| *v == source) {
                    return Err("duplicate enclosure map");
                }
                let inner = &self.plan.topology.scopes[source].spine;
                let outer = &self.scope()?.spine;
                if outer.len() <= inner.len() || !outer.ends_with(inner) {
                    return Err("outer spine must strictly extend inner spine");
                }
                self.plan.topology.scopes[target]
                    .enclosures
                    .insert(alias, source);
                if !line.eat(",") {
                    return line.finish();
                }
            }
        }
        if line.eat("input") {
            let name = line.id()?;
            self.fresh(&name)?;
            line.need("as")?;
            line.need("carrier")?;
            line.finish()?;
            let id = add(&mut self.plan.topology.nodes, Node::Input);
            self.plan.topology.scopes[target].groups.insert(name, id);
            return Ok(());
        }
        if !line.eat("loop") {
            line.need("group")?;
        }
        let name = line.id()?;
        self.fresh(&name)?;
        line.need("=")?;
        let root = self.expression(line)?;
        self.plan.topology.scopes[target].groups.insert(name, root);
        Ok(())
    }
}

/// Compile a detached pure topology description. Does not admit any witness.
/// Never try this as a fallback after rejection by the live fixture front end.
pub fn compile(src: &str) -> Result<Proposal, Diagnostic> {
    let mut compiler = Compiler::default();
    let mut header = false;
    let mut last = 0;
    for (idx, raw) in src.lines().enumerate() {
        last = idx + 1;
        if raw.trim_matches(' ').is_empty() {
            continue;
        }
        let body = raw.trim_start_matches(' ');
        let indent = raw.len() - body.len();
        if !header {
            if indent != 0
                || body
                    .split(' ')
                    .filter(|s| !s.is_empty())
                    .ne(["substrate", "pure"])
            {
                return Err(Diagnostic {
                    line: last,
                    reason: "expected substrate pure",
                });
            }
            header = true;
            continue;
        }
        Line::scan(body)
            .and_then(|mut row| compiler.row(indent, &mut row))
            .map_err(|reason| Diagnostic { line: last, reason })?;
    }
    compiler.complete_stage().map_err(|reason| Diagnostic {
        line: last.max(1),
        reason,
    })?;
    Ok(compiler.plan)
}

// Both source forms share exactly the same expression parser and node builder.
// Only the rules for resolving an earlier name depend on the surrounding form.
trait Expressions {
    fn nodes(&mut self) -> &mut Vec<Node>;
    fn reference(&mut self, line: &mut Line<'_>) -> Checked<NodeId>;
    fn expression(&mut self, line: &mut Line<'_>) -> Checked<NodeId> {
        let mut parents = Vec::new();
        let mut frame = Expression::default();
        let mut atom = true;
        while !line.peek().is_empty() {
            if atom {
                if line.eat("(") {
                    parents.push(std::mem::take(&mut frame));
                    continue;
                }
                let id = if line.peek().as_bytes()[0].is_ascii_digit() {
                    let literal = line.literal()?;
                    add(self.nodes(), literal)
                } else if let Some(alias) = named_support(line.peek()) {
                    line.take()?;
                    add(self.nodes(), alias)
                } else {
                    self.reference(line)?
                };
                frame.values.push(id);
                atom = false;
            } else if line.eat(")") {
                let parent = parents.pop().ok_or("unmatched close")?;
                let id = frame.finish(self.nodes())?;
                frame = parent;
                frame.values.push(id);
            } else if line.eat("^") {
                let count = line.nonzero()?;
                let id = frame.values.last_mut().ok_or("missing template")?;
                *id = add(
                    self.nodes(),
                    Node::Repeat {
                        template: *id,
                        count,
                    },
                );
            } else if line.eat(":") {
                let id = frame.values.last_mut().ok_or("missing operand")?;
                let node = if line.eat("ring") {
                    match self.nodes()[*id] {
                        Node::Repeat { count, .. } if count >= 2 => Node::Ring {
                            repeat: *id,
                            gates: count,
                        },
                        Node::Chain { ref links } => Node::Ring {
                            repeat: *id,
                            gates: links.len() as u64 + 1,
                        },
                        _ => return Err("ring requires at least two gates"),
                    }
                } else {
                    let width = line.nonzero()?;
                    if width % 2 == 1 {
                        return Err("odd composite qualifier unsupported");
                    }
                    Node::Enclosure { root: *id, width }
                };
                *id = add(self.nodes(), node);
            } else {
                let op = Edge::parse(line.take()?)?;
                frame.reduce(self.nodes(), op.precedence())?;
                frame.edges.push(op);
                atom = true;
            }
        }
        if atom || !parents.is_empty() {
            return Err("incomplete loop expression");
        }
        frame.finish(self.nodes())
    }
}
impl Expressions for Compiler {
    fn nodes(&mut self) -> &mut Vec<Node> {
        &mut self.plan.topology.nodes
    }
    fn reference(&mut self, line: &mut Line<'_>) -> Checked<NodeId> {
        let alias = line.id()?;
        if self.sinks.contains(&alias) {
            return Err("observer backflow");
        }
        if !line.eat(".") {
            return self
                .scope()?
                .groups
                .get(&alias)
                .copied()
                .ok_or("local group must be defined before use");
        }
        let source = *self
            .scope()?
            .enclosures
            .get(&alias)
            .ok_or("missing enclose map")?;
        let name = line.id()?;
        let root = *self.plan.topology.scopes[source]
            .groups
            .get(&name)
            .ok_or("inner group missing or passive")?;
        let target = self.active()?;
        Ok(*self.mapped.entry((source, root)).or_insert_with(|| {
            add(
                &mut self.plan.topology.nodes,
                Node::Inner {
                    source,
                    target,
                    root,
                },
            )
        }))
    }
}

/// Coordinate-prefixed groups. Each declaration records (coordinate, name, root).
/// Node::Inner indices follow first appearance of each distinct coordinate.
/// They mark pending maps. Neither order nor label establishes ascent or return.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct Fractal {
    pub declarations: Vec<(String, String, NodeId)>,
    pub nodes: Vec<Node>,
}

#[derive(Default)]
struct FractalCompiler {
    plan: Fractal,
    coordinates: BTreeMap<String, ScopeId>,
    definitions: BTreeMap<String, (ScopeId, NodeId)>,
    target: ScopeId,
    mapped: BTreeMap<(ScopeId, ScopeId, NodeId), NodeId>,
}

impl Expressions for FractalCompiler {
    fn nodes(&mut self) -> &mut Vec<Node> {
        &mut self.plan.nodes
    }

    fn reference(&mut self, line: &mut Line<'_>) -> Checked<NodeId> {
        let name = line.id()?;
        let &(source, root) = self
            .definitions
            .get(&name)
            .ok_or("unknown or forward group reference")?;
        let target = self.target;
        if source == target {
            return Ok(root);
        }
        Ok(*self
            .mapped
            .entry((target, source, root))
            .or_insert_with(|| {
                add(
                    &mut self.plan.nodes,
                    Node::Inner {
                        source,
                        target,
                        root,
                    },
                )
            }))
    }
}

impl FractalCompiler {
    fn statement(&mut self, raw: &str) -> Checked<()> {
        if raw.starts_with(' ') {
            return Err("unexpected indentation");
        }
        let mut line = Line::scan(raw)?;
        let coordinate = line.coordinate()?;
        line.need("|-")?;
        let name = line.id()?;
        if named_support(&name).is_some() || self.definitions.contains_key(&name) {
            return Err("duplicate or reserved group name");
        }
        line.need("=")?;
        let next = self.coordinates.len();
        self.target = *self.coordinates.entry(coordinate.clone()).or_insert(next);
        let root = self.expression(&mut line)?;
        self.definitions.insert(name.clone(), (self.target, root));
        self.plan.declarations.push((coordinate, name, root));
        Ok(())
    }
}

/// Compile bare `a|- name = expression` declarations without creating a window,
/// executable boundary or observation. Use the existing compiler for modules.
pub fn compile_fractal(src: &str) -> Result<Fractal, Diagnostic> {
    let mut compiler = FractalCompiler::default();
    for (index, raw) in src.lines().enumerate() {
        if raw.trim_matches(' ').is_empty() {
            continue;
        }
        compiler.statement(raw).map_err(|reason| Diagnostic {
            line: index + 1,
            reason,
        })?;
    }
    if compiler.plan.declarations.is_empty() {
        return Err(Diagnostic {
            line: 1,
            reason: "missing coordinate declaration",
        });
    }
    Ok(compiler.plan)
}
