//! The welcome tour: the screen is dimmed except for one part of the window at
//! a time, and a card beside it says what that part is for.
//!
//! The parts of the window say where they are drawn with [`mark`], every
//! frame; the tour reads those places back. A part that is not on screen (a
//! panel the user closed) gets its card in the middle, without a highlight, so
//! the texts never say where a part is. What the tour does to the app (the
//! example it opens, and putting things back) is in `app/welcome.rs`.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{
    Align, Align2, Area, Button, Color32, Context, Frame, Id, Key, Layout, Margin, Modifiers,
    Order, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2,
};

/// What the tour can point at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Spot {
    /// The Projects screen's New project and Open project buttons.
    Projects,
    /// The Project panel.
    Project,
    Palette,
    Schematic,
    Toolbar,
    Properties,
    /// The Checks and Values panels.
    Results,
    /// The Help tab of the ribbon.
    Help,
}

/// One card of the tour.
pub(crate) struct Step {
    /// The card needs the example project open (the others are shown on the
    /// Projects screen, which that replaces).
    pub in_project: bool,
    /// What it points at; none for a card in the middle of the window.
    pub spot: Option<Spot>,
    pub title: &'static str,
    /// Paragraphs are separated by a blank line.
    pub text: &'static str,
}

/// The tour, in order.
pub(crate) const STEPS: [Step; 9] = [
    Step {
        in_project: false,
        spot: None,
        title: "Welcome to Dunbrec",
        text: "Dunbrec draws circuits and runs them, with virtual instruments to measure them \
               and microcontrollers that run real programs.\n\nThis tour takes about a \
               minute. You can leave it at any time with Esc, and bring it back from the \
               Help tab.",
    },
    Step {
        in_project: false,
        spot: Some(Spot::Projects),
        title: "Start here",
        text: "Everything in Dunbrec belongs to a project. Make a new one, or open one you \
               already have; your recent projects are listed below.\n\nNext, the tour opens \
               a small example in a project of its own, which is deleted when the tour ends.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Project),
        title: "The project",
        text: "A project is a folder of related files: its circuits, and the programs its chips                run. They are listed here. Pick a circuit to open it in a tab of its own, and                right-click for more, such as adding an example.

The project in front of                you holds the example the tour opened.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Palette),
        title: "The parts palette",
        text: "Every part you can use is here, in groups, with a search box at the top. Drag a \
               part onto the schematic to place it, then click to place more.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Schematic),
        title: "The schematic",
        text: "This is your circuit: a 555 timer making an LED blink.\n\nClick a pin to start \
               a wire, drag a part to move it, and zoom with the mouse wheel.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Toolbar),
        title: "Run it, and measure it",
        text: "Run starts a live simulation, and Space pauses and resumes it. Speed slows it \
               down or speeds it up.\n\nProbe connects an instrument to a point in the \
               circuit. The oscilloscope and multimeter are here, and the Instruments tab \
               has the rest.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Properties),
        title: "Properties",
        text: "Select a part and its values show here, ready to change: a resistor's ohms, a \
               supply's voltage, the program a chip runs.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Results),
        title: "Checks and Values",
        text: "Checks points out mistakes in the circuit before you run it. Values lists the \
               voltages and currents the simulation finds.",
    },
    Step {
        in_project: true,
        spot: Some(Spot::Help),
        title: "That's the tour",
        text: "The User guide (F1) explains everything in detail. File > Add example… has \
               circuits to try, and View > Panels brings back the Assistant, a chat about your \
               circuit.\n\nTake this tour again any time from Help > Welcome tour.",
    },
];

/// The card's width, and the room kept between it and the window's edge.
const CARD_WIDTH: f32 = 340.0;
const MARGIN: f32 = 12.0;
/// The card is about this high with its longest text.
const CARD_HEIGHT: f32 = 270.0;
/// How far the highlight reaches beyond a part.
const REACH: f32 = 5.0;
const DIM: Color32 = Color32::from_black_alpha(150);

type Marks = HashMap<Spot, Rect>;

fn marks_id() -> Id {
    Id::new("tour marks")
}

/// Say where `spot` is on screen this frame.
pub(crate) fn mark(ctx: &Context, spot: Spot, rect: Rect) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Marks>(marks_id())
            .insert(spot, rect);
    });
}

/// Forget the places; each frame starts without any, so that a part that is
/// no longer drawn is not pointed at where it was.
pub(crate) fn forget_marks(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Marks>(marks_id()));
}

pub(crate) fn place_of(ctx: &Context, spot: Spot) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Marks>(marks_id()))
        .and_then(|marks| marks.get(&spot).copied())
}

/// What the user asked of the tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    Stay,
    Next,
    Back,
    /// Skipped, or reached the end.
    Finish,
}

/// The tour while it is under way.
#[derive(Debug, Default)]
pub(crate) struct Tour {
    /// The card shown, an index of [`STEPS`].
    pub step: usize,
    /// The folder of the example project, once it is made...
    pub scratch: Option<PathBuf>,
    /// ...and its project file.
    pub project_file: Option<PathBuf>,
}

impl Tour {
    pub(crate) fn last(&self) -> bool {
        self.step + 1 >= STEPS.len()
    }

    /// The keys the tour takes: Right, Down and Enter go on, Left and Up go
    /// back, Esc leaves. Any other key is not for the window behind it
    /// (Space would run the simulation there).
    fn keys(&self, ctx: &Context) -> Move {
        let none = Modifiers::NONE;
        let (next, back, leave) = ctx.input_mut(|i| {
            let next = [Key::ArrowRight, Key::Enter, Key::ArrowDown]
                .into_iter()
                .fold(false, |any, key| i.consume_key(none, key) | any);
            let back = [Key::ArrowLeft, Key::ArrowUp]
                .into_iter()
                .fold(false, |any, key| i.consume_key(none, key) | any);
            let leave = i.consume_key(none, Key::Escape);
            i.events
                .retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)));
            (next, back, leave)
        });
        if leave {
            Move::Finish
        } else if next {
            Move::Next
        } else if back && self.step > 0 {
            Move::Back
        } else {
            Move::Stay
        }
    }

    /// Draw the tour's card and the dimming around what it points at.
    pub(crate) fn show(&self, ctx: &Context) -> Move {
        let step = &STEPS[self.step.min(STEPS.len() - 1)];
        let screen = ctx.content_rect();
        // A part that is not on screen is described in the middle instead.
        let hole = step
            .spot
            .and_then(|spot| place_of(ctx, spot))
            .map(|rect| rect.expand(REACH).intersect(screen))
            .filter(|rect| rect.is_positive());
        let accent = ctx.global_style().visuals.selection.bg_fill;

        // The dimming also keeps clicks from reaching the window beneath.
        Area::new(Id::new("tour dim"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .sense(Sense::click_and_drag())
            .show(ctx, |ui| {
                ui.allocate_rect(screen, Sense::click_and_drag());
                let paint = ui.painter();
                let Some(h) = hole else {
                    paint.rect_filled(screen, 0.0, DIM);
                    return;
                };
                for around in [
                    Rect::from_min_max(screen.min, pos2(screen.max.x, h.top())),
                    Rect::from_min_max(pos2(screen.min.x, h.bottom()), screen.max),
                    Rect::from_min_max(pos2(screen.min.x, h.top()), pos2(h.left(), h.bottom())),
                    Rect::from_min_max(pos2(h.right(), h.top()), pos2(screen.max.x, h.bottom())),
                ] {
                    paint.rect_filled(around, 0.0, DIM);
                }
                paint.rect_stroke(h, 6.0, Stroke::new(2.5_f32, accent), StrokeKind::Outside);
            });

        let (at, pivot) = card_place(screen, hole);
        let mut asked = Move::Stay;
        // Above everything, the dimming included.
        Area::new(Id::new("tour card"))
            .order(Order::Tooltip)
            .fixed_pos(at)
            .pivot(pivot)
            .constrain_to(screen.shrink(MARGIN))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .inner_margin(Margin::same(16))
                    .show(ui, |ui| {
                        ui.set_width(CARD_WIDTH - 32.0);
                        ui.label(RichText::new(step.title).size(17.0).strong());
                        ui.add_space(6.0);
                        ui.label(step.text);
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let count = format!("{} of {}", self.step + 1, STEPS.len());
                            ui.label(RichText::new(count).weak());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let label = if self.last() { "Done" } else { "Next" };
                                let next = Button::new(RichText::new(label).strong())
                                    .fill(accent)
                                    .min_size(Vec2::new(64.0, 26.0));
                                if ui.add(next).clicked() {
                                    asked = Move::Next;
                                }
                                if self.step > 0 && ui.button("Back").clicked() {
                                    asked = Move::Back;
                                }
                                if !self.last()
                                    && ui.add(Button::new("Skip tour").frame(false)).clicked()
                                {
                                    asked = Move::Finish;
                                }
                            });
                        });
                    });
            });

        match self.keys(ctx) {
            Move::Stay => asked,
            keyed => keyed,
        }
    }
}

/// Where the card goes and which of its points sits there: beside what is
/// highlighted, on the side with the most room, or in the middle when nothing
/// is highlighted or it fills most of the window.
fn card_place(screen: Rect, hole: Option<Rect>) -> (Pos2, Align2) {
    let middle = (screen.center(), Align2::CENTER_CENTER);
    let Some(h) = hole else { return middle };
    if h.width() > screen.width() * 0.6 && h.height() > screen.height() * 0.6 {
        return (h.center(), Align2::CENTER_CENTER);
    }
    let (below, above) = (screen.bottom() - h.bottom(), h.top() - screen.top());
    let (right, left) = (screen.right() - h.right(), h.left() - screen.left());
    let x = h.center().x.clamp(
        screen.left() + CARD_WIDTH * 0.5 + MARGIN,
        screen.right() - CARD_WIDTH * 0.5 - MARGIN,
    );
    let y = h.center().y.clamp(
        screen.top() + CARD_HEIGHT * 0.5,
        screen.bottom() - CARD_HEIGHT * 0.5,
    );
    if below >= CARD_HEIGHT {
        (pos2(x, h.bottom() + MARGIN), Align2::CENTER_TOP)
    } else if above >= CARD_HEIGHT {
        (pos2(x, h.top() - MARGIN), Align2::CENTER_BOTTOM)
    } else if right >= CARD_WIDTH + 2.0 * MARGIN {
        (pos2(h.right() + MARGIN, y), Align2::LEFT_CENTER)
    } else if left >= CARD_WIDTH + 2.0 * MARGIN {
        (pos2(h.left() - MARGIN, y), Align2::RIGHT_CENTER)
    } else {
        // Nothing beside it has room: over it, and it is large.
        (h.center(), Align2::CENTER_CENTER)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RunWithContext as _;
    use egui::{Event, RawInput};

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 800.0))
    }

    fn input(keys: &[Key]) -> RawInput {
        let mut input = RawInput {
            screen_rect: Some(screen()),
            ..RawInput::default()
        };
        for &key in keys {
            input.events.push(Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        input
    }

    fn frame(tour: &Tour, input: RawInput) -> Move {
        let ctx = Context::default();
        let mut asked = Move::Stay;
        let _ = ctx.run(input, |ctx| asked = tour.show(ctx));
        asked
    }

    #[test]
    fn every_card_says_something_and_the_screens_are_in_order() {
        for step in &STEPS {
            assert!(!step.title.is_empty() && !step.text.is_empty());
        }
        assert!(STEPS[0].spot.is_none() && !STEPS[0].in_project);
        // The cards on the Projects screen come first, then those on the example.
        let first = STEPS.iter().position(|s| s.in_project).unwrap();
        assert!(STEPS[..first].iter().all(|s| !s.in_project));
        assert!(STEPS[first..].iter().all(|s| s.in_project));
    }

    #[test]
    fn keys_move_through_the_tour_and_escape_leaves_it() {
        let mut tour = Tour::default();
        assert_eq!(frame(&tour, RawInput::default()), Move::Stay);
        for key in [Key::Enter, Key::ArrowRight, Key::ArrowDown] {
            assert_eq!(frame(&tour, input(&[key])), Move::Next, "{key:?}");
        }
        assert_eq!(frame(&tour, input(&[Key::Escape])), Move::Finish);
        // There is nothing before the first card.
        assert_eq!(frame(&tour, input(&[Key::ArrowLeft])), Move::Stay);
        tour.step = 1;
        for key in [Key::ArrowLeft, Key::ArrowUp] {
            assert_eq!(frame(&tour, input(&[key])), Move::Back, "{key:?}");
        }
        tour.step = STEPS.len() - 1;
        assert!(tour.last());
    }

    #[test]
    fn other_keys_are_not_for_the_window_behind() {
        let tour = Tour::default();
        let ctx = Context::default();
        let mut left = usize::MAX;
        let mut input = input(&[Key::Space]);
        input.events.push(Event::Text("x".into()));
        let _ = ctx.run(input, |ctx| {
            tour.show(ctx);
            left = ctx.input(|i| i.events.len());
        });
        assert_eq!(left, 0);
    }

    #[test]
    fn the_card_goes_where_there_is_room() {
        let s = screen();
        // Under a bar at the top, over one at the bottom.
        let bar = |y: f32| Rect::from_min_size(pos2(0.0, y), Vec2::new(1200.0, 40.0));
        let (at, pivot) = card_place(s, Some(bar(30.0)));
        assert_eq!(pivot, Align2::CENTER_TOP);
        assert!(at.y > 70.0);
        assert_eq!(card_place(s, Some(bar(700.0))).1, Align2::CENTER_BOTTOM);
        // Beside a tall part, on the side with room.
        let tall = |x: f32| Rect::from_min_size(pos2(x, 100.0), Vec2::new(150.0, 600.0));
        let (at, pivot) = card_place(s, Some(tall(0.0)));
        assert_eq!((at.x, pivot), (150.0 + MARGIN, Align2::LEFT_CENTER));
        let (at, pivot) = card_place(s, Some(tall(1050.0)));
        assert_eq!((at.x, pivot), (1050.0 - MARGIN, Align2::RIGHT_CENTER));
        // In the middle with nothing to point at, and over what fills the window.
        assert_eq!(card_place(s, None).1, Align2::CENTER_CENTER);
        let big = Rect::from_min_size(pos2(150.0, 60.0), Vec2::new(900.0, 700.0));
        assert_eq!(
            card_place(s, Some(big)),
            (big.center(), Align2::CENTER_CENTER)
        );
    }

    #[test]
    fn places_are_forgotten_between_frames() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(10.0, 10.0));
        mark(&ctx, Spot::Help, rect);
        assert_eq!(place_of(&ctx, Spot::Help), Some(rect));
        assert_eq!(place_of(&ctx, Spot::Palette), None);
        forget_marks(&ctx);
        assert_eq!(place_of(&ctx, Spot::Help), None);
    }
}
