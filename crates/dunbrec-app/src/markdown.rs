//! Showing the Markdown a language model writes: headings, bold and italic,
//! lists, tables and code.
//!
//! The text is read into [`Block`]s first, which is tested without drawing.
//! Anything not handled shows as the words it holds, so nothing is lost.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, FontFamily, FontId, Label, Layout, TextStyle, Ui, vec2};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use crate::math::{self, Equation};

/// A run of text in one style.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    code: bool,
    /// In an equation: 1 raised, -1 lowered.
    level: i8,
    /// This span is an equation to draw on a line of its own, `text` its
    /// source.
    display: bool,
}

type Cell = Vec<Span>;

#[derive(Debug, PartialEq, Eq)]
enum Block {
    Paragraph(Vec<Span>),
    /// With its level, 1 the largest.
    Heading(u8, Vec<Span>),
    /// A line of a list, `depth` lists inside the first. The marker is empty
    /// for a further paragraph of the same item.
    Item {
        depth: usize,
        marker: String,
        spans: Vec<Span>,
    },
    /// Rows of cells, the first the headings.
    Table(Vec<Vec<Cell>>),
    Code(String),
    Rule,
}

#[derive(Default)]
struct Reader {
    blocks: Vec<Block>,
    spans: Vec<Span>,
    bold: usize,
    italic: usize,
    /// The lists open, each with its next number if it is numbered.
    lists: Vec<Option<u64>>,
    marker: Option<String>,
    heading: Option<u8>,
    table: Option<Vec<Vec<Cell>>>,
    row: Vec<Cell>,
    code: Option<String>,
    /// The address of an open link, and where its text began.
    link: Option<(String, usize)>,
    /// The equations taken out of the text before it was read.
    equations: Vec<Equation>,
}

impl Reader {
    /// A span in the styles now open.
    fn span(&self, text: String) -> Span {
        Span {
            text,
            bold: self.bold > 0,
            italic: self.italic > 0,
            ..Span::default()
        }
    }

    /// Text that may hold the numbers of equations, which are put back.
    fn text(&mut self, text: &str, code: bool) {
        let mut rest = text;
        while let Some((before, after)) = rest.split_once(math::BEFORE) {
            let Some((number, after)) = after.split_once(math::AFTER) else {
                break;
            };
            self.plain(before, code);
            let found = number
                .parse::<usize>()
                .ok()
                .and_then(|n| self.equations.get(n).cloned());
            if let Some(equation) = found {
                self.equation(&equation);
            }
            rest = after;
        }
        self.plain(rest, code);
    }

    fn plain(&mut self, text: &str, code: bool) {
        if text.is_empty() {
            return;
        }
        if let Some(block) = &mut self.code {
            block.push_str(&crate::fonts::showable(text));
            return;
        }
        let mut span = self.span(crate::fonts::showable(text));
        span.code = code;
        self.spans.push(span);
    }

    fn equation(&mut self, equation: &Equation) {
        // In a block of code (which only an indented one can reach) and when
        // not understood, it stands as it was written.
        if self.code.is_some() {
            let mark = if equation.display { "$$" } else { "$" };
            self.plain(&format!("{mark}{}{mark}", equation.source), true);
            return;
        }
        // A table has no room for a line of its own.
        if equation.display && self.table.is_none() {
            let mut span = self.span(equation.source.clone());
            span.display = true;
            self.spans.push(span);
            return;
        }
        match math::parse(&equation.source) {
            Some(node) => {
                for run in math::inline(&node) {
                    let mut span = self.span(run.text);
                    span.italic = run.italic;
                    span.level = run.level;
                    self.spans.push(span);
                }
            }
            None => self.plain(&equation.source, true),
        }
    }

    /// End the block of text being gathered, if there is any.
    fn flush(&mut self) {
        let spans = std::mem::take(&mut self.spans);
        if spans.is_empty() {
            return;
        }
        self.blocks.push(if let Some(level) = self.heading {
            Block::Heading(level, spans)
        } else if let Some(depth) = self.lists.len().checked_sub(1) {
            Block::Item {
                depth,
                marker: self.marker.take().unwrap_or_default(),
                spans,
            }
        } else {
            Block::Paragraph(spans)
        });
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Heading { level, .. } => {
                self.flush();
                self.heading = Some(level as u8);
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.marker = Some(match self.lists.last_mut() {
                    Some(Some(next)) => {
                        let marker = format!("{next}.");
                        *next += 1;
                        marker
                    }
                    _ => "•".to_string(),
                });
            }
            Tag::Strong => self.bold += 1,
            Tag::Emphasis => self.italic += 1,
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::Table(_) => {
                self.flush();
                self.table = Some(Vec::new());
            }
            Tag::Link { dest_url, .. } => {
                self.link = Some((dest_url.to_string(), self.spans.len()));
            }
            Tag::BlockQuote(_) => self.flush(),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Item | TagEnd::HtmlBlock => self.flush(),
            TagEnd::Heading(_) => {
                self.flush();
                self.heading = None;
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::CodeBlock => {
                if let Some(code) = self.code.take() {
                    self.blocks
                        .push(Block::Code(code.trim_end_matches('\n').to_string()));
                }
            }
            TagEnd::TableCell => self.row.push(std::mem::take(&mut self.spans)),
            TagEnd::TableHead | TagEnd::TableRow => {
                let row = std::mem::take(&mut self.row);
                if let Some(table) = &mut self.table {
                    table.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.blocks.push(Block::Table(table));
                }
            }
            TagEnd::Link => {
                // The address is shown too, so that it can be seen and copied.
                if let Some((address, from)) = self.link.take() {
                    let said: String = self.spans[from.min(self.spans.len())..]
                        .iter()
                        .map(|s| s.text.as_str())
                        .collect();
                    if said != address {
                        self.text(&format!(" ({address})"), false);
                    }
                }
            }
            _ => {}
        }
    }
}

fn read(text: &str) -> Vec<Block> {
    let (text, equations) = math::extract(text);
    let mut reader = Reader {
        equations,
        ..Reader::default()
    };
    for event in Parser::new_ext(&text, Options::ENABLE_TABLES) {
        match event {
            Event::Start(tag) => reader.start(tag),
            Event::End(tag) => reader.end(tag),
            // Anything that looks like HTML is text like any other.
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => reader.text(&t, false),
            Event::Code(t) => reader.text(&t, true),
            // A model means its line breaks.
            Event::SoftBreak | Event::HardBreak => reader.text("\n", false),
            Event::Rule => {
                reader.flush();
                reader.blocks.push(Block::Rule);
            }
            _ => {}
        }
    }
    reader.flush();
    reader.blocks
}

/// `spans` laid out as one piece of text, `scale` times the usual size and,
/// if `strong`, all of it bright.
fn job(ui: &Ui, spans: &[Span], scale: f32, strong: bool) -> LayoutJob {
    let body = TextStyle::Body.resolve(ui.style());
    let size = body.size * scale;
    let visuals = ui.visuals();
    let mut job = LayoutJob::default();
    for span in spans {
        let font = if span.code {
            FontId::new(size, FontFamily::Monospace)
        } else {
            FontId::new(size, body.family.clone())
        };
        // There is no bold face: bold text is the brighter color.
        let color = if strong || span.bold {
            visuals.strong_text_color()
        } else {
            visuals.text_color()
        };
        let mut format = TextFormat::simple(font, color);
        format.italics = span.italic;
        if span.level != 0 {
            format.font_id.size = size * 0.72;
            format.valign = if span.level > 0 {
                Align::TOP
            } else {
                Align::BOTTOM
            };
        }
        if span.code {
            format.background = visuals.code_bg_color;
        }
        job.append(&span.text, 0.0, format);
    }
    job
}

/// `spans` as text, with each equation of its own drawn between what comes
/// before and after it.
fn label(ui: &mut Ui, spans: &[Span], scale: f32, strong: bool) {
    ui.vertical(|ui| {
        let size = TextStyle::Body.resolve(ui.style()).size * scale;
        for piece in spans.chunk_by(|a, b| !a.display && !b.display) {
            if let [one] = piece
                && one.display
            {
                math::show(ui, &one.text, size * 1.15);
                continue;
            }
            // The line breaks beside an equation are made by its own line.
            let mut piece = piece.to_vec();
            while piece.first().is_some_and(|s| s.text.trim().is_empty()) {
                piece.remove(0);
            }
            while piece.last().is_some_and(|s| s.text.trim().is_empty()) {
                piece.pop();
            }
            if !piece.is_empty() {
                let job = job(ui, &piece, scale, strong);
                ui.add(Label::new(job).selectable(true).wrap());
            }
        }
    });
}

/// A table fitted to the width there is, each cell wrapping in its column.
fn table(ui: &mut Ui, rows: &[Vec<Cell>]) {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    if columns == 0 {
        return;
    }
    // Columns with more to say are wider, within limits.
    let weights: Vec<f32> = (0..columns)
        .map(|c| {
            rows.iter()
                .filter_map(|row| row.get(c))
                .map(|cell| cell.iter().map(|s| s.text.chars().count()).sum::<usize>())
                .max()
                .unwrap_or(0)
                .clamp(8, 40) as f32
        })
        .collect();
    let total: f32 = weights.iter().sum();
    egui::Frame::group(ui.style()).show(ui, |ui| {
        let gaps = ui.spacing().item_spacing.x * (columns - 1) as f32;
        let room = (ui.available_width() - gaps).max(0.0);
        for (r, row) in rows.iter().enumerate() {
            ui.horizontal_top(|ui| {
                for (cell, weight) in row.iter().zip(&weights) {
                    let width = room * weight / total;
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(width);
                            label(ui, cell, 1.0, r == 0);
                        },
                    );
                }
            });
            if r + 1 < rows.len() {
                ui.separator();
            }
        }
    });
}

/// Draw the Markdown `text`.
pub(crate) fn show(ui: &mut Ui, text: &str) {
    for (i, block) in read(text).iter().enumerate() {
        // Lines of a list stay together; other blocks stand apart.
        if i > 0 && !matches!(block, Block::Item { .. }) {
            ui.add_space(4.0);
        }
        match block {
            Block::Paragraph(spans) => label(ui, spans, 1.0, false),
            Block::Heading(level, spans) => {
                if i > 0 {
                    ui.add_space(4.0);
                }
                let scale = match level {
                    1 => 1.35,
                    2 => 1.2,
                    _ => 1.08,
                };
                label(ui, spans, scale, true);
            }
            Block::Item {
                depth,
                marker,
                spans,
            } => {
                ui.horizontal_top(|ui| {
                    let step = TextStyle::Body.resolve(ui.style()).size * 1.5;
                    ui.add_space(step * *depth as f32);
                    ui.allocate_ui_with_layout(
                        vec2(step, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(step);
                            ui.label(marker);
                        },
                    );
                    label(ui, spans, 1.0, false);
                });
            }
            Block::Table(rows) => table(ui, rows),
            Block::Code(code) => {
                let spans = [Span {
                    text: code.clone(),
                    code: true,
                    ..Span::default()
                }];
                label(ui, &spans, 1.0, false);
            }
            Block::Rule => {
                ui.separator();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;

    fn words(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// Each block as a short line.
    fn outline(text: &str) -> Vec<String> {
        read(text)
            .iter()
            .map(|b| match b {
                Block::Paragraph(s) => format!("p {}", words(s)),
                Block::Heading(n, s) => format!("h{n} {}", words(s)),
                Block::Item {
                    depth,
                    marker,
                    spans,
                } => format!("i{depth} {marker} {}", words(spans)),
                Block::Table(rows) => {
                    let rows: Vec<String> = rows
                        .iter()
                        .map(|r| r.iter().map(|c| words(c)).collect::<Vec<_>>().join("|"))
                        .collect();
                    format!("t {}", rows.join(" / "))
                }
                Block::Code(c) => format!("c {c}"),
                Block::Rule => "rule".into(),
            })
            .collect()
    }

    #[test]
    fn headings_lists_and_tables_are_read() {
        let text = "Intro with **bold**.\n\n## The cycle\n1. **Start:** low\n2. Then:\n   - inner\n\n\
                    | Part | Job |\n|---|---|\n| C1 | `CTRL` noise |\n\n---\n    x = 1\n";
        assert_eq!(
            outline(text),
            [
                "p Intro with bold.",
                "h2 The cycle",
                "i0 1. Start: low",
                "i0 2. Then:",
                "i1 • inner",
                "t Part|Job / C1|CTRL noise",
                "rule",
                "c x = 1",
            ]
        );
    }

    #[test]
    fn styles_are_kept_and_the_marks_are_not_shown() {
        let blocks = read("a **b** *c* `d` e");
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("{blocks:?}");
        };
        assert_eq!(words(spans), "a b c d e");
        let of = |t: &str| spans.iter().find(|s| s.text == t).unwrap();
        assert!(of("b").bold && !of("b").italic);
        assert!(of("c").italic);
        assert!(of("d").code);
    }

    #[test]
    fn nothing_a_circuit_answer_holds_is_lost() {
        // Names with underscores and stars, arrows, tags, breaks and links.
        assert_eq!(
            outline("X_N001 is 2 * 3\nV1 → R1 <user> [docs](https://a.example)"),
            ["p X_N001 is 2 * 3\nV1 → R1 <user> docs (https://a.example)"]
        );
        // A numbered list that does not start at one keeps its numbers.
        assert_eq!(outline("3. c\n4. d"), ["i0 3. c", "i0 4. d"]);
        // An answer still arriving.
        assert_eq!(outline("**Cha"), ["p **Cha"]);
        assert!(outline("").is_empty());
    }

    #[test]
    fn equations_survive_markdown_and_are_shown() {
        // Underscores, stars and backslashes that Markdown would take.
        assert_eq!(
            outline(r"- Gain \(A_{v} = 1 + R_f/R_g\), $a*b*c$"),
            ["i0 • Gain Av = 1 + Rf/Rg, a * b * c"]
        );
        let blocks = read("Cut-off:\n\\[\nf_c = \\frac{1}{2\\pi RC}\n\\]\nwhere");
        let Block::Paragraph(spans) = &blocks[0] else {
            panic!("{blocks:?}");
        };
        let alone: Vec<&str> = spans
            .iter()
            .filter(|s| s.display)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(alone, [r"f_c = \frac{1}{2\pi RC}"]);
        // In a table it stays in its cell; what is not understood stays as
        // written.
        assert_eq!(
            outline("|a|\n|-|\n|$$x^2$$|\n\n$\\foo{1}$"),
            ["t a / x2", "p \\foo{1}"]
        );
    }

    #[test]
    fn it_draws_in_a_narrow_panel() {
        let ctx = egui::Context::default();
        let text = "## Parts\n| Part | Job |\n|---|---|\n| R1, R2, C2 | Set the timing of the \
                    whole circuit, which is a long thing to say |\n\n- one\n";
        let mut used = 0.0;
        let _ = ctx.run_headless(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.allocate_ui(vec2(300.0, 400.0), |ui| {
                    ui.set_max_width(300.0);
                    show(ui, text);
                    used = ui.min_rect().width();
                });
            });
        });
        assert!(used > 0.0 && used <= 301.0, "{used}");
    }
}
