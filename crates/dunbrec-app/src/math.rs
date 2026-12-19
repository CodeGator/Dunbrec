//! The equations a language model writes, in the usual part of LaTeX's maths.
//!
//! [`extract`] takes them out of a text before it is read as Markdown, which
//! would otherwise eat their backslashes and underscores. [`parse`] reads one
//! into a tree. In a sentence it is then written as text ([`inline`]), which
//! wraps and can be selected like the rest; on a line of its own it is drawn
//! ([`show`]), with fractions stacked. What is not understood (a matrix, say)
//! is shown as it was written.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Galley, Pos2, Sense, Stroke, TextStyle, Ui, Vec2, vec2};

// ---------------------------------------------------------------------------
// Finding equations in a text

/// An equation as it was written, without its marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Equation {
    pub source: String,
    /// On a line of its own.
    pub display: bool,
}

/// Stand before and after the number of an equation taken out of a text.
pub(crate) const BEFORE: char = '\u{E000}';
pub(crate) const AFTER: char = '\u{E001}';

/// `text` with each equation replaced by its number between [`BEFORE`] and
/// [`AFTER`], and the equations. Code is left alone, as is a mark that is not
/// closed (an answer still arriving).
pub(crate) fn extract(text: &str) -> (String, Vec<Equation>) {
    let text: String = text
        .chars()
        .filter(|&c| c != BEFORE && c != AFTER)
        .collect();
    let mut out = String::with_capacity(text.len());
    let mut found = Vec::new();
    let mut rest = text.as_str();
    while let Some(c) = rest.chars().next() {
        if c == '`' {
            // Code runs to as many backticks as began it.
            let ticks = rest.len() - rest.trim_start_matches('`').len();
            let end = rest[ticks..]
                .find(&rest[..ticks])
                .map_or(ticks, |at| at + 2 * ticks);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        if let Some((source, display, length)) = equation_at(rest) {
            out.push(BEFORE);
            out.push_str(&found.len().to_string());
            out.push(AFTER);
            found.push(Equation {
                source: source.trim().to_string(),
                display,
            });
            rest = &rest[length..];
            continue;
        }
        // An escaped sign is passed over with its backslash.
        let length = match rest.strip_prefix('\\').and_then(|r| r.chars().next()) {
            Some(next) => 1 + next.len_utf8(),
            None => c.len_utf8(),
        };
        out.push_str(&rest[..length]);
        rest = &rest[length..];
    }
    (out, found)
}

/// The equation `text` begins with: its source, whether it stands alone, and
/// how much of `text` it takes.
fn equation_at(text: &str) -> Option<(&str, bool, usize)> {
    for (open, close, display) in [
        ("$$", "$$", true),
        ("\\[", "\\]", true),
        ("\\(", "\\)", false),
    ] {
        if let Some(body) = text.strip_prefix(open) {
            let end = body.find(close)?;
            let source = &body[..end];
            // A blank line ends the paragraph, so this was no pair.
            if source.trim().is_empty() || source.contains("\n\n") {
                return None;
            }
            return Some((source, display, open.len() + end + close.len()));
        }
    }
    // A single dollar, which is also money: the marks must hug the equation,
    // on one line, with no digit after the second.
    let body = text.strip_prefix('$')?;
    if body.starts_with(|c: char| c.is_whitespace() || c == '$') {
        return None;
    }
    let mut escaped = false;
    for (at, c) in body.char_indices() {
        match c {
            '\n' => return None,
            '$' if !escaped => {
                let hugs = !body[..at].ends_with(char::is_whitespace);
                let money = body[at + 1..].starts_with(|c: char| c.is_ascii_digit());
                return (hugs && !money).then(|| (&body[..at], false, at + 2));
            }
            _ => escaped = c == '\\' && !escaped,
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Reading one

/// What a sign is, which decides the space around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Class {
    Ordinary,
    /// A name written upright and set apart: sin, ln, max.
    Function,
    Binary,
    Relation,
    Open,
    Close,
    Punctuation,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Node {
    Sign {
        text: String,
        class: Class,
        italic: bool,
    },
    Row(Vec<Node>),
    Space(f32),
    Fraction(Box<Node>, Box<Node>),
    Root {
        index: Option<Box<Node>>,
        body: Box<Node>,
    },
    Script {
        base: Box<Node>,
        below: Option<Box<Node>>,
        above: Option<Box<Node>>,
    },
    /// A sum, product or integral. `stacked` ones take their limits above and
    /// below.
    Big {
        sign: char,
        stacked: bool,
    },
    /// Between delimiters that grow with it; an empty one is not drawn.
    Fenced {
        open: &'static str,
        close: &'static str,
        body: Box<Node>,
    },
    /// A mark over the body: a combining sign, or a line for `None`.
    Accent(Option<char>, Box<Node>),
    Boxed(Box<Node>),
    /// Lines of columns. `aligned` ones meet at every second column's start.
    Lines {
        rows: Vec<Vec<Node>>,
        aligned: bool,
    },
}

/// Names written upright.
const FUNCTIONS: [&str; 22] = [
    "sin", "cos", "tan", "cot", "sec", "csc", "arcsin", "arccos", "arctan", "sinh", "cosh", "tanh",
    "ln", "log", "lg", "exp", "max", "min", "lim", "det", "arg", "deg",
];

/// The sign a command stands for.
fn symbol(name: &str) -> Option<(&'static str, Class)> {
    use Class::{Binary, Close, Open, Ordinary, Punctuation, Relation};
    let ordinary = |s| Some((s, Ordinary));
    match name {
        "alpha" => ordinary("α"),
        "beta" => ordinary("β"),
        "gamma" => ordinary("γ"),
        "delta" => ordinary("δ"),
        "epsilon" | "varepsilon" => ordinary("ε"),
        "zeta" => ordinary("ζ"),
        "eta" => ordinary("η"),
        "theta" => ordinary("θ"),
        "kappa" => ordinary("κ"),
        "lambda" => ordinary("λ"),
        "mu" | "micro" => ordinary("µ"),
        "nu" => ordinary("ν"),
        "xi" => ordinary("ξ"),
        "pi" => ordinary("π"),
        "rho" => ordinary("ρ"),
        "sigma" => ordinary("σ"),
        "tau" => ordinary("τ"),
        "phi" | "varphi" => ordinary("φ"),
        "chi" => ordinary("χ"),
        "psi" => ordinary("ψ"),
        "omega" => ordinary("ω"),
        "Gamma" => ordinary("Γ"),
        "Delta" => ordinary("Δ"),
        "Theta" => ordinary("Θ"),
        "Lambda" => ordinary("Λ"),
        "Pi" => ordinary("Π"),
        "Sigma" => ordinary("Σ"),
        "Phi" => ordinary("Φ"),
        "Psi" => ordinary("Ψ"),
        "Omega" | "ohm" => ordinary("Ω"),
        "infty" => ordinary("∞"),
        "partial" => ordinary("∂"),
        "angle" => ordinary("∠"),
        "circ" | "degree" => ordinary("°"),
        "prime" => ordinary("′"),
        "ldots" | "dots" | "cdots" => ordinary("…"),
        "%" => ordinary("%"),
        "$" => ordinary("$"),
        "#" => ordinary("#"),
        "&" => ordinary("&"),
        "_" => ordinary("_"),
        "pm" => Some(("±", Binary)),
        "mp" => Some(("∓", Binary)),
        "times" => Some(("×", Binary)),
        "div" => Some(("÷", Binary)),
        "cdot" => Some(("·", Binary)),
        "ast" => Some(("*", Binary)),
        "parallel" | "|" => Some(("∥", Binary)),
        "approx" => Some(("≈", Relation)),
        "sim" => Some(("∼", Relation)),
        "simeq" | "cong" => Some(("≈", Relation)),
        "equiv" => Some(("≡", Relation)),
        "neq" | "ne" => Some(("≠", Relation)),
        "le" | "leq" => Some(("≤", Relation)),
        "ge" | "geq" => Some(("≥", Relation)),
        "ll" => Some(("≪", Relation)),
        "gg" => Some(("≫", Relation)),
        "propto" => Some(("∝", Relation)),
        "to" | "rightarrow" | "longrightarrow" => Some(("→", Relation)),
        "leftarrow" => Some(("←", Relation)),
        "leftrightarrow" => Some(("↔", Relation)),
        "Rightarrow" | "implies" => Some(("⇒", Relation)),
        "mid" | "vert" => Some(("|", Ordinary)),
        "{" | "lbrace" => Some(("{", Open)),
        "}" | "rbrace" => Some(("}", Close)),
        "langle" => Some(("⟨", Open)),
        "rangle" => Some(("⟩", Close)),
        "colon" => Some((":", Punctuation)),
        _ => None,
    }
}

fn space(name: &str) -> Option<f32> {
    // In ems.
    match name {
        "," => Some(0.17),
        ":" | ">" => Some(0.22),
        ";" | " " | "\n" => Some(0.28),
        "!" => Some(-0.1),
        "quad" => Some(1.0),
        "qquad" => Some(2.0),
        _ => None,
    }
}

fn sign(text: impl Into<String>, class: Class) -> Node {
    Node::Sign {
        text: text.into(),
        class,
        italic: false,
    }
}

/// `nodes` as one.
fn row(mut nodes: Vec<Node>) -> Node {
    if nodes.len() == 1 {
        nodes.remove(0)
    } else {
        Node::Row(nodes)
    }
}

/// The deepest one thing may sit inside another.
const DEPTH: usize = 24;

/// What ended a run of signs.
#[derive(Debug, PartialEq, Eq)]
enum Stop {
    End,
    Brace,
    Bracket,
    Right,
    Column,
    Line,
    EndOf,
}

struct Reader<'a> {
    rest: &'a str,
    depth: usize,
}

impl<'a> Reader<'a> {
    fn next(&mut self) -> Option<char> {
        let c = self.rest.chars().next()?;
        self.rest = &self.rest[c.len_utf8()..];
        Some(c)
    }

    fn skip_space(&mut self) {
        self.rest = self.rest.trim_start();
    }

    /// The name after a backslash: letters, or a single other sign.
    fn name(&mut self) -> Option<&'a str> {
        let rest = self.rest;
        let letters = rest.len()
            - rest
                .trim_start_matches(|c: char| c.is_ascii_alphabetic())
                .len();
        let length = if letters > 0 {
            letters
        } else {
            rest.chars().next()?.len_utf8()
        };
        self.rest = &rest[length..];
        Some(&rest[..length])
    }

    /// The text between braces, as it stands.
    fn braced(&mut self) -> Option<&'a str> {
        self.skip_space();
        let body = self.rest.strip_prefix('{')?;
        let mut open = 0;
        let mut escaped = false;
        for (at, c) in body.char_indices() {
            match c {
                '{' if !escaped => open += 1,
                '}' if !escaped && open == 0 => {
                    self.rest = &body[at + 1..];
                    return Some(&body[..at]);
                }
                '}' if !escaped => open -= 1,
                _ => {}
            }
            escaped = c == '\\' && !escaped;
        }
        None
    }

    /// Signs up to whatever ends them. `]` ends them only if `bracket`.
    fn run(&mut self, bracket: bool) -> Option<(Vec<Node>, Stop)> {
        let mut nodes: Vec<Node> = Vec::new();
        loop {
            self.skip_space();
            let Some(c) = self.rest.chars().next() else {
                return Some((nodes, Stop::End));
            };
            match c {
                '}' => {
                    self.next();
                    return Some((nodes, Stop::Brace));
                }
                ']' if bracket => {
                    self.next();
                    return Some((nodes, Stop::Bracket));
                }
                '&' => {
                    self.next();
                    return Some((nodes, Stop::Column));
                }
                '^' | '_' => {
                    self.next();
                    let argument = Box::new(self.argument()?);
                    // Both marks of one base are one thing.
                    let (base, mut below, mut above) = match nodes.pop() {
                        Some(Node::Script { base, below, above }) => (base, below, above),
                        Some(other) => (Box::new(other), None, None),
                        None => (Box::new(Node::Row(Vec::new())), None, None),
                    };
                    let place = if c == '^' { &mut above } else { &mut below };
                    if place.is_some() {
                        return None;
                    }
                    *place = Some(argument);
                    nodes.push(Node::Script { base, below, above });
                }
                '\\' => {
                    self.next();
                    let name = self.name()?;
                    match name {
                        "\\" => return Some((nodes, Stop::Line)),
                        "right" => return Some((nodes, Stop::Right)),
                        "end" => return Some((nodes, Stop::EndOf)),
                        _ => nodes.extend(self.command(name)?),
                    }
                }
                _ => nodes.push(self.character()?),
            }
        }
    }

    /// One letter, digit or sign; a whole number is one.
    fn character(&mut self) -> Option<Node> {
        use Class::{Binary, Close, Open, Ordinary, Punctuation, Relation};
        let c = self.next()?;
        Some(match c {
            '{' => self.group()?,
            '0'..='9' => {
                let mut number = c.to_string();
                while let Some(d) = self.rest.chars().next() {
                    let point =
                        d == '.' && self.rest[1..].starts_with(|c: char| c.is_ascii_digit());
                    if !d.is_ascii_digit() && !point {
                        break;
                    }
                    number.push(d);
                    self.next();
                }
                sign(number, Ordinary)
            }
            'a'..='z' | 'A'..='Z' => Node::Sign {
                text: c.to_string(),
                class: Ordinary,
                italic: true,
            },
            '+' => sign("+", Binary),
            '-' => sign("−", Binary),
            '*' => sign("*", Binary),
            '=' => sign("=", Relation),
            '<' => sign("<", Relation),
            '>' => sign(">", Relation),
            '≈' | '≤' | '≥' | '≠' | '→' => sign(c.to_string(), Relation),
            '×' | '·' | '±' | '∥' => sign(c.to_string(), Binary),
            '(' | '[' => sign(c.to_string(), Open),
            ')' | ']' => sign(c.to_string(), Close),
            ',' | ';' => sign(c.to_string(), Punctuation),
            '\'' => sign("′", Ordinary),
            '~' => Node::Space(0.28),
            '$' | '#' => return None,
            _ => sign(c.to_string(), Ordinary),
        })
    }

    /// What follows an opening brace.
    fn group(&mut self) -> Option<Node> {
        self.depth += 1;
        if self.depth > DEPTH {
            return None;
        }
        let (nodes, stop) = self.run(false)?;
        self.depth -= 1;
        (stop == Stop::Brace).then(|| row(nodes))
    }

    /// What a command or mark takes: a group, a command or one character.
    fn argument(&mut self) -> Option<Node> {
        self.skip_space();
        let c = self.next()?;
        match c {
            '{' => self.group(),
            '\\' => {
                let name = self.name()?;
                self.depth += 1;
                if self.depth > DEPTH {
                    return None;
                }
                let nodes = self.command(name)?;
                self.depth -= 1;
                Some(row(nodes))
            }
            '0'..='9' => Some(sign(c.to_string(), Class::Ordinary)),
            '}' | '^' | '_' | '&' => None,
            _ => {
                let mut one = Reader {
                    rest: &c.to_string(),
                    depth: self.depth,
                }
                .character()?;
                // A lone sign as a mark is not spaced.
                if let Node::Sign { class, .. } = &mut one {
                    *class = Class::Ordinary;
                }
                Some(one)
            }
        }
    }

    fn delimiter(&mut self) -> Option<&'static str> {
        self.skip_space();
        Some(match self.next()? {
            '(' => "(",
            ')' => ")",
            '[' => "[",
            ']' => "]",
            '|' => "|",
            '.' => "",
            '\\' => match self.name()? {
                "{" | "lbrace" => "{",
                "}" | "rbrace" => "}",
                "|" => "‖",
                "vert" | "lvert" | "rvert" => "|",
                "langle" => "⟨",
                "rangle" => "⟩",
                _ => return None,
            },
            _ => return None,
        })
    }

    fn command(&mut self, name: &str) -> Option<Vec<Node>> {
        if let Some((text, class)) = symbol(name) {
            return Some(vec![sign(text, class)]);
        }
        if let Some(ems) = space(name) {
            return Some(vec![Node::Space(ems)]);
        }
        if FUNCTIONS.contains(&name) {
            return Some(vec![sign(name, Class::Function)]);
        }
        let node = match name {
            "frac" | "dfrac" | "tfrac" => {
                let top = self.argument()?;
                Node::Fraction(Box::new(top), Box::new(self.argument()?))
            }
            "sqrt" => {
                self.skip_space();
                let mut index = None;
                if let Some(rest) = self.rest.strip_prefix('[') {
                    self.rest = rest;
                    let (nodes, stop) = self.run(true)?;
                    if stop != Stop::Bracket {
                        return None;
                    }
                    index = Some(Box::new(row(nodes)));
                }
                Node::Root {
                    index,
                    body: Box::new(self.argument()?),
                }
            }
            "sum" | "prod" => Node::Big {
                sign: if name == "sum" { '∑' } else { '∏' },
                stacked: true,
            },
            "int" | "oint" => Node::Big {
                sign: if name == "int" { '∫' } else { '∮' },
                stacked: false,
            },
            // Which side the limits go is decided by the sign.
            "limits" | "nolimits" | "displaystyle" | "textstyle" => return Some(Vec::new()),
            "big" | "Big" | "bigg" | "Bigg" | "bigl" | "bigr" | "Bigl" | "Bigr" => {
                return Some(Vec::new());
            }
            "text" | "textrm" | "textbf" | "textit" | "mbox" => {
                sign(words(self.braced()?)?, Class::Ordinary)
            }
            "operatorname" => sign(words(self.braced()?)?, Class::Function),
            "mathrm" | "mathbf" | "boldsymbol" | "mathsf" | "mathit" => {
                let mut body = self.argument()?;
                if name != "mathit" {
                    upright(&mut body);
                }
                body
            }
            "overline" | "bar" => Node::Accent(None, Box::new(self.argument()?)),
            "hat" => Node::Accent(Some('^'), Box::new(self.argument()?)),
            "tilde" => Node::Accent(Some('~'), Box::new(self.argument()?)),
            "vec" => Node::Accent(Some('→'), Box::new(self.argument()?)),
            "dot" => Node::Accent(Some('·'), Box::new(self.argument()?)),
            "boxed" => Node::Boxed(Box::new(self.argument()?)),
            "left" => {
                let open = self.delimiter()?;
                self.depth += 1;
                if self.depth > DEPTH {
                    return None;
                }
                let (nodes, stop) = self.run(false)?;
                self.depth -= 1;
                if stop != Stop::Right {
                    return None;
                }
                Node::Fenced {
                    open,
                    close: self.delimiter()?,
                    body: Box::new(row(nodes)),
                }
            }
            "begin" => self.environment()?,
            _ => return None,
        };
        Some(vec![node])
    }

    fn environment(&mut self) -> Option<Node> {
        let name = self.braced()?;
        let aligned = match name {
            "aligned" | "align" | "align*" | "split" => true,
            "gathered" | "gather" | "gather*" | "equation" | "equation*" | "cases" => false,
            _ => return None,
        };
        self.depth += 1;
        if self.depth > DEPTH {
            return None;
        }
        let (rows, stop) = self.lines()?;
        self.depth -= 1;
        if stop != Stop::EndOf || self.braced()? != name {
            return None;
        }
        Some(if name == "cases" {
            Node::Fenced {
                open: "{",
                close: "",
                body: Box::new(Node::Lines {
                    rows,
                    aligned: false,
                }),
            }
        } else {
            Node::Lines { rows, aligned }
        })
    }

    /// Lines parted by `\\`, their columns by `&`.
    fn lines(&mut self) -> Option<(Vec<Vec<Node>>, Stop)> {
        let mut rows = Vec::new();
        let mut cells = Vec::new();
        loop {
            let (nodes, stop) = self.run(false)?;
            cells.push(row(nodes));
            match stop {
                Stop::Column => {}
                Stop::Line => rows.push(std::mem::take(&mut cells)),
                _ => {
                    // Nothing follows a last `\\`.
                    if cells != [Node::Row(Vec::new())] {
                        rows.push(cells);
                    }
                    return Some((rows, stop));
                }
            }
        }
    }
}

/// The words of `\text{…}`.
fn words(source: &str) -> Option<String> {
    let mut reader = Reader {
        rest: source,
        depth: 0,
    };
    let mut out = String::new();
    while let Some(c) = reader.next() {
        match c {
            '\\' => {
                let name = reader.name()?;
                match symbol(name) {
                    Some((text, _)) => out.push_str(text),
                    None => {
                        space(name)?;
                        out.push(' ');
                    }
                }
            }
            '{' | '}' | '$' => {}
            '~' => out.push(' '),
            _ => out.push(c),
        }
    }
    Some(out)
}

fn upright(node: &mut Node) {
    match node {
        Node::Sign { italic, .. } => *italic = false,
        Node::Row(nodes) => nodes.iter_mut().for_each(upright),
        Node::Script { base, below, above } => {
            upright(base);
            below.iter_mut().chain(above).for_each(|n| upright(n));
        }
        _ => {}
    }
}

/// `source` as a tree, or `None` if something in it is not understood.
pub(crate) fn parse(source: &str) -> Option<Node> {
    let mut reader = Reader {
        rest: source,
        depth: 0,
    };
    let (mut rows, stop) = reader.lines()?;
    if stop != Stop::End {
        return None;
    }
    Some(match rows.as_mut_slice() {
        [] => Node::Row(Vec::new()),
        [cells] if cells.len() == 1 => cells.remove(0),
        _ => {
            let aligned = rows.iter().any(|cells| cells.len() > 1);
            Node::Lines { rows, aligned }
        }
    })
}

/// A sign that can be drawn: see [`crate::fonts::showable`].
fn shown(text: &str) -> String {
    crate::fonts::showable(text)
}

/// Whether a sign between two things is spaced: not a minus that only negates.
fn spaced(before: Option<&Node>) -> bool {
    match before {
        None => false,
        Some(Node::Sign { class, .. }) => !matches!(
            class,
            Class::Binary | Class::Relation | Class::Open | Class::Punctuation
        ),
        Some(Node::Space(_)) => false,
        Some(_) => true,
    }
}

// ---------------------------------------------------------------------------
// In a sentence

/// Text in one style: `level` is 1 raised, -1 lowered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run {
    pub text: String,
    pub italic: bool,
    pub level: i8,
}

fn put(runs: &mut Vec<Run>, text: &str, italic: bool, level: i8) {
    match runs.last_mut() {
        Some(last) if last.italic == italic && last.level == level => last.text.push_str(text),
        _ => runs.push(Run {
            text: text.to_string(),
            italic,
            level,
        }),
    }
}

/// Whether `node` needs brackets as the top (or, if `bottom`, the bottom) of
/// a fraction written on one line.
fn needs_brackets(node: &Node, bottom: bool) -> bool {
    match node {
        Node::Row(nodes) => {
            let sum = nodes.iter().any(|n| {
                matches!(
                    n,
                    Node::Sign {
                        class: Class::Binary | Class::Relation,
                        ..
                    }
                )
            });
            sum || (bottom && nodes.len() > 1)
        }
        Node::Fraction(..) => true,
        _ => false,
    }
}

fn write(node: &Node, before: Option<&Node>, level: i8, runs: &mut Vec<Run>) {
    let bracketed = |node: &Node, needed: bool, level: i8, runs: &mut Vec<Run>| {
        if needed {
            put(runs, "(", false, level);
        }
        write(node, None, level, runs);
        if needed {
            put(runs, ")", false, level);
        }
    };
    match node {
        Node::Sign {
            text,
            class,
            italic,
        } => {
            let text = shown(text);
            // Marks are small, and not spaced out.
            let apart = level == 0;
            match class {
                Class::Binary if apart && spaced(before) => {
                    put(runs, &format!(" {text} "), false, level);
                }
                Class::Relation if apart => put(runs, &format!(" {text} "), false, level),
                Class::Punctuation if apart => put(runs, &format!("{text} "), false, level),
                Class::Function => {
                    if matches!(
                        before,
                        Some(Node::Sign {
                            class: Class::Ordinary,
                            ..
                        })
                    ) {
                        put(runs, " ", false, level);
                    }
                    put(runs, &text, false, level);
                }
                _ => put(runs, &text, *italic, level),
            }
        }
        Node::Row(nodes) => {
            let mut last: Option<&Node> = before;
            for n in nodes {
                // A function's name is set apart from what it is of.
                let name = matches!(
                    last,
                    Some(Node::Sign {
                        class: Class::Function,
                        ..
                    })
                );
                let open = matches!(
                    n,
                    Node::Sign {
                        class: Class::Open,
                        ..
                    } | Node::Fenced { .. }
                );
                if name && !open {
                    put(runs, " ", false, level);
                }
                write(n, last, level, runs);
                last = Some(n);
            }
        }
        Node::Space(ems) => {
            if *ems > 0.0 {
                put(runs, " ", false, level);
            }
        }
        Node::Fraction(top, bottom) => {
            bracketed(top, needs_brackets(top, false), level, runs);
            put(runs, "/", false, level);
            bracketed(bottom, needs_brackets(bottom, true), level, runs);
        }
        Node::Root { index, body } => {
            if let Some(index) = index {
                write(index, None, 1, runs);
            }
            put(runs, "√", false, level);
            let long = !matches!(**body, Node::Sign { .. });
            bracketed(body, long, level, runs);
        }
        Node::Script { base, below, above } => {
            write(base, before, level, runs);
            if let Some(below) = below {
                write(below, None, -1, runs);
            }
            match above.as_deref() {
                // A degree sign is already raised.
                Some(Node::Sign { text, .. }) if text == "°" => put(runs, text, false, level),
                Some(above) => write(above, None, 1, runs),
                None => {}
            }
        }
        Node::Big { sign, .. } => put(runs, &sign.to_string(), false, level),
        Node::Fenced { open, close, body } => {
            put(runs, &shown(open), false, level);
            write(body, None, level, runs);
            put(runs, &shown(close), false, level);
        }
        Node::Accent(mark, body) => {
            write(body, before, level, runs);
            let combining = match mark {
                None => '\u{0304}',
                Some('^') => '\u{0302}',
                Some('~') => '\u{0303}',
                Some('→') => '\u{20D7}',
                Some(_) => '\u{0307}',
            };
            put(runs, &combining.to_string(), false, level);
        }
        Node::Boxed(body) => write(body, before, level, runs),
        Node::Lines { rows, .. } => {
            for (i, cells) in rows.iter().enumerate() {
                if i > 0 {
                    put(runs, "; ", false, level);
                }
                for cell in cells {
                    write(cell, None, level, runs);
                }
            }
        }
    }
}

/// `node` as text for a sentence.
pub(crate) fn inline(node: &Node) -> Vec<Run> {
    let mut runs = Vec::new();
    write(node, None, 0, &mut runs);
    runs
}

// ---------------------------------------------------------------------------
// On a line of its own

enum Part {
    /// With the distance from its top to its baseline.
    Text(Arc<Galley>, f32),
    Line(Vec<Vec2>),
}

/// Something laid out, measured from the left end of its baseline: `up` above
/// it and `down` below.
#[derive(Default)]
struct Set {
    width: f32,
    up: f32,
    down: f32,
    parts: Vec<(Vec2, Part)>,
}

impl Set {
    /// Add `other` with its baseline's left end at `at`.
    fn place(&mut self, other: Set, at: Vec2) {
        self.width = self.width.max(at.x + other.width);
        self.up = self.up.max(other.up - at.y);
        self.down = self.down.max(other.down + at.y);
        self.parts
            .extend(other.parts.into_iter().map(|(p, part)| (p + at, part)));
    }

    /// Add `other` after what there is.
    fn then(&mut self, other: Set) {
        let at = vec2(self.width, 0.0);
        self.place(other, at);
    }

    fn line(&mut self, points: &[(f32, f32)]) {
        let points = points.iter().map(|&(x, y)| vec2(x, y)).collect();
        self.parts.push((Vec2::ZERO, Part::Line(points)));
    }

    fn gap(&mut self, width: f32) {
        self.width += width;
    }
}

struct Setter<'a> {
    ui: &'a Ui,
    color: Color32,
}

impl Setter<'_> {
    fn text(&self, text: &str, size: f32, italic: bool) -> Set {
        let family = TextStyle::Body.resolve(self.ui.style()).family;
        let mut format = TextFormat::simple(FontId::new(size, family), self.color);
        format.italics = italic;
        let mut job = LayoutJob::default();
        job.append(&shown(text), 0.0, format);
        let galley = self.ui.fonts_mut(|f| f.layout_job(job));
        let baseline = galley
            .rows
            .first()
            .and_then(|r| r.glyphs.first().map(|g| r.pos.y + g.pos.y))
            .unwrap_or(size * 0.8);
        // A slanted letter leans past its width.
        let lean = if italic { size * 0.08 } else { 0.0 };
        Set {
            width: galley.size().x + lean,
            up: size * 0.75,
            down: size * 0.25,
            parts: vec![(Vec2::ZERO, Part::Text(galley, baseline))],
        }
    }

    /// A delimiter `up` above and `down` below the baseline.
    fn delimiter(&self, which: &str, size: f32, up: f32, down: f32) -> Set {
        if which.is_empty() {
            return Set::default();
        }
        // The size of the text will do for what is no taller.
        if up + down <= size * 1.35 {
            return self.text(which, size, false);
        }
        let width = size * 0.34;
        let (top, bottom) = (-up, down);
        let middle = (top + bottom) / 2.0;
        let mut set = Set {
            width: width + size * 0.12,
            up,
            down,
            parts: Vec::new(),
        };
        // Drawn as an opening one, and mirrored for a closing one.
        let closing = matches!(which, ")" | "]" | "}" | "⟩");
        let x = |at: f32| {
            let at = if closing { 1.0 - at } else { at };
            size * 0.06 + at * width
        };
        match which {
            "(" | ")" => {
                let points: Vec<(f32, f32)> = (0..=16)
                    .map(|i| {
                        let t = i as f32 / 16.0 * 2.0 - 1.0;
                        (x(0.15 + 0.7 * t * t), middle + t * (bottom - top) / 2.0)
                    })
                    .collect();
                set.line(&points);
            }
            "[" | "]" => set.line(&[
                (x(0.85), top),
                (x(0.25), top),
                (x(0.25), bottom),
                (x(0.85), bottom),
            ]),
            "{" | "}" => {
                let bend = (size * 0.25).min((bottom - top) / 4.0);
                set.line(&[
                    (x(0.95), top),
                    (x(0.55), top + bend * 0.5),
                    (x(0.55), middle - bend),
                    (x(0.05), middle),
                    (x(0.55), middle + bend),
                    (x(0.55), bottom - bend * 0.5),
                    (x(0.95), bottom),
                ]);
            }
            "⟨" | "⟩" => set.line(&[(x(0.85), top), (x(0.15), middle), (x(0.85), bottom)]),
            "‖" => {
                set.line(&[(x(0.25), top), (x(0.25), bottom)]);
                set.line(&[(x(0.7), top), (x(0.7), bottom)]);
            }
            _ => set.line(&[(x(0.5), top), (x(0.5), bottom)]),
        }
        set
    }

    /// `node` at `size`; `small` inside a mark, where signs are not spaced.
    fn set(&self, node: &Node, before: Option<&Node>, size: f32, small: bool) -> Set {
        // The height of a fraction's line and the middle of a minus.
        let axis = size * 0.28;
        match node {
            Node::Sign {
                text,
                class,
                italic,
            } => {
                let (left, right) = match class {
                    _ if small => (0.0, 0.0),
                    Class::Binary if spaced(before) => (0.22, 0.22),
                    Class::Relation => (0.28, 0.28),
                    Class::Punctuation => (0.0, 0.2),
                    Class::Function => (0.1, 0.0),
                    _ => (0.0, 0.0),
                };
                let mut set = Set::default();
                set.gap(left * size);
                set.then(self.text(text, size, *italic));
                set.gap(right * size);
                set
            }
            Node::Row(nodes) => {
                let mut set = Set {
                    up: size * 0.75,
                    down: size * 0.25,
                    ..Set::default()
                };
                let mut last: Option<&Node> = before;
                for n in nodes {
                    let name = matches!(
                        last.map(base_of),
                        Some(
                            Node::Sign {
                                class: Class::Function,
                                ..
                            } | Node::Big { .. }
                        )
                    );
                    let open = matches!(
                        n,
                        Node::Sign {
                            class: Class::Open,
                            ..
                        } | Node::Fenced { .. }
                    );
                    if name && !open {
                        set.gap(size * 0.17);
                    }
                    set.then(self.set(n, last, size, small));
                    last = Some(n);
                }
                set
            }
            Node::Space(ems) => Set {
                width: ems * size,
                ..Set::default()
            },
            Node::Fraction(top, bottom) => {
                let inner = if small { size * 0.9 } else { size };
                let top = self.set(top, None, inner, small);
                let bottom = self.set(bottom, None, inner, small);
                let width = top.width.max(bottom.width) + size * 0.3;
                let clear = size * 0.18;
                let mut set = Set::default();
                set.line(&[(size * 0.04, -axis), (width - size * 0.04, -axis)]);
                let above = vec2((width - top.width) / 2.0, -axis - clear - top.down);
                let below = vec2((width - bottom.width) / 2.0, -axis + clear + bottom.up);
                set.place(top, above);
                set.place(bottom, below);
                set.width = width + size * 0.1;
                set
            }
            Node::Root { index, body } => {
                let body = self.set(body, None, size, small);
                let index = index
                    .as_deref()
                    .map(|n| self.set(n, None, size * 0.6, true));
                let start = index
                    .as_ref()
                    .map_or(0.0, |i| (i.width - size * 0.25).max(0.0));
                let roof = body.up + size * 0.18;
                let foot = body.down;
                let hook = size * 0.55;
                let width = start + hook + body.width + size * 0.12;
                let mut set = Set::default();
                set.line(&[
                    (start, -size * 0.25),
                    (start + hook * 0.2, -size * 0.34),
                    (start + hook * 0.5, foot),
                    (start + hook * 0.85, -roof),
                    (width, -roof),
                ]);
                if let Some(index) = index {
                    set.place(index, vec2(0.0, -size * 0.5));
                }
                set.place(body, vec2(start + hook, 0.0));
                set.width = width + size * 0.08;
                set.up = set.up.max(roof + size * 0.05);
                set.down = set.down.max(foot);
                set
            }
            Node::Script { base, below, above } => {
                let stacked = matches!(**base, Node::Big { stacked: true, .. })
                    || matches!(&**base, Node::Sign { text, .. } if text == "lim" || text == "max" || text == "min");
                let core = self.set(base, before, size, small);
                let mark = (size * 0.7).max(9.0);
                // A degree sign is already raised.
                let degree =
                    matches!(above.as_deref(), Some(Node::Sign { text, .. }) if text == "°");
                let above = above
                    .as_deref()
                    .map(|n| self.set(n, None, if degree { size } else { mark }, true));
                let below = below.as_deref().map(|n| self.set(n, None, mark, true));
                let (up, down, across) = (core.up, core.down, core.width);
                let mut set = Set::default();
                if stacked && !small {
                    let width = [&above, &below]
                        .iter()
                        .filter_map(|s| s.as_ref().map(|s| s.width))
                        .fold(across, f32::max);
                    set.place(core, vec2((width - across) / 2.0, 0.0));
                    if let Some(s) = above {
                        let at = vec2((width - s.width) / 2.0, -up - s.down);
                        set.place(s, at);
                    }
                    if let Some(s) = below {
                        let at = vec2((width - s.width) / 2.0, down + s.up);
                        set.place(s, at);
                    }
                    set.width = width + size * 0.1;
                } else {
                    set.place(core, Vec2::ZERO);
                    // Marks sit by the corners of a tall base.
                    let raise = (up - size * 0.35).max(size * 0.38);
                    let lower = (down - size * 0.05).max(size * 0.18);
                    if let Some(s) = above {
                        let y = if degree { 0.0 } else { -raise };
                        set.place(s, vec2(across, y));
                    }
                    if let Some(s) = below {
                        set.place(s, vec2(across, lower));
                    }
                    set.gap(size * 0.04);
                }
                set
            }
            Node::Big { sign, .. } => {
                let big = size * 1.6;
                let glyph = self.text(&sign.to_string(), big, false);
                let mut set = Set::default();
                // Centred on the fraction line's height.
                let drop = big * 0.28 - axis;
                set.place(glyph, vec2(0.0, drop));
                set.gap(size * 0.08);
                set
            }
            Node::Fenced { open, close, body } => {
                let body = self.set(body, None, size, small);
                // As far above the fraction line as below.
                let half = (body.up - axis).max(body.down + axis);
                let (up, down) = (half + axis, half - axis);
                let mut set = Set::default();
                set.then(self.delimiter(open, size, up, down));
                set.then(body);
                set.then(self.delimiter(close, size, up, down));
                set
            }
            Node::Accent(mark, body) => {
                let body = self.set(body, before, size, small);
                let (width, up) = (body.width, body.up);
                let mut set = Set::default();
                set.place(body, Vec2::ZERO);
                match mark {
                    None => set.line(&[(width * 0.05, -up - 1.0), (width * 0.95, -up - 1.0)]),
                    Some(mark) => {
                        let mark = self.text(&mark.to_string(), size * 0.7, false);
                        let at = vec2((width - mark.width) / 2.0, -up + size * 0.2);
                        set.place(mark, at);
                    }
                }
                set.up = set.up.max(up + size * 0.2);
                set
            }
            Node::Boxed(body) => {
                let body = self.set(body, None, size, small);
                let pad = size * 0.3;
                let (width, up, down) = (body.width + 2.0 * pad, body.up + pad, body.down + pad);
                let mut set = Set {
                    width,
                    up,
                    down,
                    parts: Vec::new(),
                };
                set.line(&[
                    (0.0, -up),
                    (width, -up),
                    (width, down),
                    (0.0, down),
                    (0.0, -up),
                ]);
                set.place(body, vec2(pad, 0.0));
                set
            }
            Node::Lines { rows, aligned } => {
                let cells: Vec<Vec<Set>> = rows
                    .iter()
                    .map(|cells| {
                        cells
                            .iter()
                            .enumerate()
                            .map(|(i, cell)| {
                                // A relation after `&` is spaced as usual.
                                let before =
                                    (*aligned && i % 2 == 1).then(|| sign("x", Class::Ordinary));
                                self.set(cell, before.as_ref(), size, small)
                            })
                            .collect()
                    })
                    .collect();
                let columns = cells.iter().map(Vec::len).max().unwrap_or(0);
                let widths: Vec<f32> = (0..columns)
                    .map(|c| {
                        cells
                            .iter()
                            .filter_map(|row| row.get(c))
                            .map(|s| s.width)
                            .fold(0.0, f32::max)
                    })
                    .collect();
                let widest: f32 = cells
                    .iter()
                    .map(|row| row.iter().map(|s| s.width).sum())
                    .fold(0.0, f32::max);
                let mut set = Set::default();
                let mut y = 0.0;
                for (r, row) in cells.into_iter().enumerate() {
                    let up = row.iter().map(|s| s.up).fold(size * 0.75, f32::max);
                    let down = row.iter().map(|s| s.down).fold(size * 0.25, f32::max);
                    if r > 0 {
                        y += up + size * 0.35;
                    }
                    let single = row.len() == 1 && !*aligned;
                    let mut x = 0.0;
                    for (c, cell) in row.into_iter().enumerate() {
                        let spare = widths[c] - cell.width;
                        let shift = if *aligned && c % 2 == 0 {
                            spare
                        } else if single && columns == 1 {
                            (widest - cell.width) / 2.0
                        } else {
                            0.0
                        };
                        set.place(cell, vec2(x + shift, y));
                        x += widths[c];
                        if !*aligned {
                            x += size;
                        }
                    }
                    y += down;
                }
                // Centred on the line it stands in.
                let drop = (set.down - set.up) / 2.0 + axis;
                let mut centred = Set::default();
                centred.place(set, vec2(0.0, -drop));
                centred
            }
        }
    }
}

/// The base of a script, or the thing itself.
fn base_of(node: &Node) -> &Node {
    match node {
        Node::Script { base, .. } => base,
        other => other,
    }
}

/// Draw `equation` on a line of its own, `size` points high. Right-clicking it
/// offers its source to copy.
pub(crate) fn show(ui: &mut Ui, equation: &str, size: f32) {
    let response = egui::ScrollArea::horizontal()
        .id_salt(ui.next_auto_id())
        .show(ui, |ui| {
            let color = ui.visuals().text_color();
            let Some(node) = parse(equation) else {
                let source = egui::RichText::new(equation).monospace();
                return ui.add(egui::Label::new(source).sense(Sense::click()).wrap());
            };
            let set = Setter { ui, color }.set(&node, None, size, false);
            let margin = vec2(size * 0.8, size * 0.2);
            let room = vec2(set.width, set.up + set.down) + 2.0 * margin;
            let (rect, response) = ui.allocate_exact_size(room, Sense::click());
            if ui.is_rect_visible(rect) {
                paint(ui, set, rect.min + margin, color, size);
            }
            response
        })
        .inner;
    response.context_menu(|ui| {
        if ui.button("Copy equation").clicked() {
            ui.ctx().copy_text(equation.to_string());
            ui.close();
        }
    });
}

fn paint(ui: &Ui, set: Set, top_left: Pos2, color: Color32, size: f32) {
    let origin = top_left + vec2(0.0, set.up);
    let stroke = Stroke::new((size / 14.0).max(1.0), color);
    for (at, part) in set.parts {
        match part {
            Part::Text(galley, baseline) => {
                ui.painter()
                    .galley(origin + at - vec2(0.0, baseline), galley, color);
            }
            Part::Line(points) => {
                let points = points.into_iter().map(|p| origin + at + p).collect();
                ui.painter().add(egui::Shape::line(points, stroke));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;

    fn found(text: &str) -> Vec<(String, bool)> {
        extract(text)
            .1
            .into_iter()
            .map(|e| (e.source, e.display))
            .collect()
    }

    /// As text, raised marks after `^` and lowered after `_`.
    fn said(source: &str) -> String {
        let node = parse(source).unwrap_or_else(|| panic!("not read: {source}"));
        inline(&node)
            .iter()
            .map(|r| match r.level {
                1 => format!("^{{{}}}", r.text),
                -1 => format!("_{{{}}}", r.text),
                _ => r.text.clone(),
            })
            .collect()
    }

    #[test]
    fn the_four_kinds_of_marks_are_found() {
        let text = r"So $V_{out}$ and \(I = V/R\), then $$f = 1$$ or \[ g = 2 \].";
        assert_eq!(
            found(text),
            [
                ("V_{out}".to_string(), false),
                ("I = V/R".to_string(), false),
                ("f = 1".to_string(), true),
                ("g = 2".to_string(), true),
            ]
        );
        let (left, _) = extract("a $x$ b");
        assert_eq!(left, format!("a {BEFORE}0{AFTER} b"));
    }

    #[test]
    fn money_code_and_unfinished_marks_are_left_alone() {
        for text in [
            "It costs $5 and $10 today",
            r"Escaped \$x\$ signs",
            "Code `$x$` and ``\\(y\\)``",
            "Still arriving: $$ f = \\frac{1}",
            "Half \\( open",
            "A lone $ sign",
            "$$\n\nnot a pair$$",
        ] {
            assert_eq!(extract(text), (text.to_string(), Vec::new()), "{text}");
        }
    }

    #[test]
    fn what_a_circuit_answer_uses_is_read() {
        assert_eq!(said(r"f_c = \frac{1}{2\pi RC}"), "f_{c} = 1/(2πRC)");
        assert_eq!(
            said(r"V_{out} = V_{in} \cdot \frac{R_2}{R_1 + R_2}"),
            "V_{out} = V_{in} · R_{2}/(R_{1} + R_{2})"
        );
        assert_eq!(said(r"I \approx -10^{-6}\,\text{A}"), "I ≈ −10^{−6} A");
        assert_eq!(said(r"R = 4.7\,\mathrm{k}\Omega"), "R = 4.7 kΩ");
        assert_eq!(said(r"\sqrt{LC} \ll \sqrt 2"), "√(LC) << √2");
        assert_eq!(said(r"R_1 \parallel R_2"), "R_{1} || R_{2}");
        assert_eq!(said(r"\ln 2 \times \ln(3)"), "ln 2 × ln(3)");
        assert_eq!(said(r"25^\circ\text{C}, 90^{\circ}"), "25°C, 90°");
        for display in [
            r"\left( 1 + \frac{R_f}{R_g} \right) V_{in}",
            r"\begin{aligned} a &= b \\ &= c \end{aligned}",
            r"V = \begin{cases} 5 & \text{on} \\ 0 & \text{off} \end{cases}",
            r"\sum_{n=1}^{N} \int_0^T x\,dt",
            r"\boxed{\sqrt[3]{\bar{x} + \hat y}}",
            r"a = 1 \\ b = 2",
        ] {
            assert!(parse(display).is_some(), "{display}");
        }
    }

    #[test]
    fn lines_are_parted_at_double_backslashes() {
        let rows = |source: &str| match parse(source) {
            Some(Node::Lines { rows, .. }) => rows.len(),
            other => panic!("{source}: {other:?}"),
        };
        assert_eq!(
            rows(r"\begin{aligned} a &= b \\ &= c \\ &= d \end{aligned}"),
            3
        );
        assert_eq!(rows(r"\begin{gathered} a \\ b \\ \end{gathered}"), 2);
        assert_eq!(rows(r"a = 1 \\ b = 2"), 2);
    }

    #[test]
    fn what_is_not_understood_is_refused_not_half_shown() {
        for source in [
            r"\begin{pmatrix} 1 \end{pmatrix}",
            r"\nonsense{x}",
            r"\frac{1}",
            "x^",
            "x^1^2",
            "{x",
            "x}",
            r"\left( x",
        ] {
            assert_eq!(parse(source), None, "{source}");
        }
        // Nor does nesting without end overflow anything.
        assert_eq!(parse(&"{".repeat(100_000)), None);
        assert_eq!(parse(&r"\sqrt".repeat(100_000)), None);
        assert_eq!(parse(&r"\left(".repeat(100_000)), None);
    }

    #[test]
    fn equations_are_drawn_and_fractions_are_taller() {
        let ctx = egui::Context::default();
        let heights = std::cell::RefCell::new(Vec::new());
        let _ = ctx.run_headless(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for source in [
                    "a = b",
                    r"a = \frac{b}{c}",
                    r"\left[ \sum_{i}^{n} \sqrt[3]{\frac{a}{b}} \right\} \boxed{\vec v}",
                    r"\begin{aligned} a &= b \\ &= c \end{aligned}",
                    r"\begin{matrix}1\end{matrix}",
                ] {
                    let before = ui.cursor().top();
                    show(ui, source, 15.0);
                    heights.borrow_mut().push(ui.cursor().top() - before);
                }
            });
        });
        let heights = heights.borrow();
        assert!(heights.iter().all(|&h| h > 0.0), "{heights:?}");
        assert!(heights[1] > heights[0] * 1.5, "{heights:?}");
    }
}
