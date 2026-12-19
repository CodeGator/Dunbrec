//! The window for choosing an example: categories on the left, and on the
//! right the examples of the one chosen, each with what it shows.

use egui::text::LayoutJob;
use egui::{Align, FontId, Layout, RichText, ScrollArea, TextFormat, Ui, vec2};

use crate::dialog::{self, Dialog};
use crate::examples::{Category, examples};

/// The window's width and the height of its two lists (points), where the
/// screen has room.
const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 320.0;
/// The width of the list of categories.
const CATEGORIES: f32 = 200.0;

/// The window, while it is open.
pub(crate) struct ExamplesWindow {
    category: Category,
    /// The chosen example's place in [`examples`].
    chosen: usize,
}

/// The place of the first example of `category`.
fn first_of(category: Category) -> usize {
    let found = examples().iter().position(|e| e.category == category);
    found.unwrap_or(0)
}

impl ExamplesWindow {
    /// Open at `category`, with its first example chosen.
    pub(crate) fn new(category: Category) -> Self {
        Self {
            category,
            chosen: first_of(category),
        }
    }

    pub(crate) fn category(&self) -> Category {
        self.category
    }

    /// Draw the window. `None` while it is open; `Some(None)` when the user
    /// cancelled; `Some(Some(i))` to add example `i`.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> Option<Option<usize>> {
        let screen = ctx.content_rect().size();
        let width = WIDTH.min(screen.x - 80.0).max(dialog::WIDTH);
        let height = HEIGHT.min(screen.y - 200.0).max(120.0);
        let mut double_clicked = false;
        let answer = Dialog {
            id: "examples",
            kind: dialog::Kind::Info,
            title: "Add an example",
            buttons: &["Add", "Cancel"],
            default: 0,
            cancel: Some(1),
        }
        .show_wide(ctx, width, |ui| {
            // A row of one height, whatever the lists hold.
            let row = vec2(ui.available_width(), height);
            ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Min), |ui| {
                ui.set_height(height);
                ui.vertical(|ui| {
                    ui.set_width(CATEGORIES);
                    self.categories(ui, height);
                });
                ui.separator();
                ui.vertical(|ui| double_clicked = self.list(ui, height));
            });
        });
        match answer {
            Some(0) => Some(Some(self.chosen)),
            Some(_) => Some(None),
            None => double_clicked.then_some(Some(self.chosen)),
        }
    }
    fn categories(&mut self, ui: &mut Ui, height: f32) {
        ScrollArea::vertical()
            .id_salt("example categories")
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for category in Category::ALL {
                    let text = RichText::new(category.name()).size(15.0);
                    let button = egui::Button::selectable(self.category == category, text)
                        .min_size(vec2(CATEGORIES - 12.0, 32.0));
                    if ui.add(button).clicked() && self.category != category {
                        *self = Self::new(category);
                    }
                }
            });
    }

    /// The examples of the category. True if one was double-clicked.
    fn list(&mut self, ui: &mut Ui, height: f32) -> bool {
        let mut open = false;
        ScrollArea::vertical()
            .id_salt(("examples", self.category.name()))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (i, example) in examples().iter().enumerate() {
                    if example.category != self.category {
                        continue;
                    }
                    let wide = ui.available_width() - 12.0;
                    let text = entry(ui, example.name, example.about, wide);
                    let button =
                        egui::Button::selectable(self.chosen == i, text).min_size(vec2(wide, 48.0));
                    let response = ui.add(button);
                    if response.clicked() {
                        self.chosen = i;
                    }
                    open |= response.double_clicked();
                }
            });
        open
    }
}

/// An example's name with what it shows beneath, wrapped to `width`.
fn entry(ui: &egui::Ui, name: &str, about: &str, width: f32) -> LayoutJob {
    let visuals = ui.visuals();
    let mut job = LayoutJob::default();
    job.wrap.max_width = width - 12.0;
    let format = |size, color| TextFormat {
        font_id: FontId::proportional(size),
        color,
        ..Default::default()
    };
    job.append(name, 0.0, format(15.0, visuals.strong_text_color()));
    job.append("\n", 0.0, format(15.0, visuals.strong_text_color()));
    job.append(about, 0.0, format(13.0, visuals.text_color()));
    job
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;
    use egui::{Context, Event, Key, Modifiers, RawInput};

    fn key(key: Key) -> RawInput {
        let mut input = RawInput::default();
        input.events.push(Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        input
    }

    fn frame(window: &mut ExamplesWindow, input: RawInput) -> Option<Option<usize>> {
        let ctx = Context::default();
        let mut answer = None;
        let _ = ctx.run(input, |ctx| answer = window.show(ctx));
        answer
    }

    #[test]
    fn every_category_has_examples_and_each_example_says_what_it_shows() {
        for category in Category::ALL {
            let first = &examples()[first_of(category)];
            assert_eq!(first.category, category, "{}", category.name());
        }
        for example in examples() {
            assert!(!example.about.is_empty(), "{}", example.name);
        }
    }

    #[test]
    fn enter_opens_the_first_of_the_category_and_escape_cancels() {
        let mut window = ExamplesWindow::new(Category::Timers);
        assert_eq!(frame(&mut window, RawInput::default()), None);
        let Some(Some(i)) = frame(&mut window, key(Key::Enter)) else {
            panic!("nothing opened");
        };
        assert_eq!(examples()[i].name, "555 LED blinker");
        assert_eq!(frame(&mut window, key(Key::Escape)), Some(None));
        assert_eq!(window.category(), Category::Timers);
    }
}
