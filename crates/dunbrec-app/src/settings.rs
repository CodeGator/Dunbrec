//! User settings kept between sessions (via eframe's storage).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub(crate) const STORAGE_KEY: &str = "dunbrec.settings";
/// Most recent files remembered.
const RECENT_LIMIT: usize = 8;
/// Most projects the Projects screen remembers (it shows them in pages).
pub(crate) const RECENT_PROJECT_LIMIT: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    pub(crate) fn preference(self) -> egui::ThemePreference {
        match self {
            Theme::System => egui::ThemePreference::System,
            Theme::Light => egui::ThemePreference::Light,
            Theme::Dark => egui::ThemePreference::Dark,
        }
    }
}

/// The scale temperatures are shown and typed in. Circuits always keep theirs
/// in degrees Celsius.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum TempUnit {
    #[default]
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    pub(crate) const ALL: [TempUnit; 2] = [TempUnit::Celsius, TempUnit::Fahrenheit];

    pub(crate) fn symbol(self) -> &'static str {
        match self {
            TempUnit::Celsius => "°C",
            TempUnit::Fahrenheit => "°F",
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            TempUnit::Celsius => "Celsius (°C)",
            TempUnit::Fahrenheit => "Fahrenheit (°F)",
        }
    }

    /// A temperature given in degrees Celsius, in this scale.
    pub(crate) fn in_unit(self, c: f64) -> f64 {
        match self {
            TempUnit::Celsius => c,
            TempUnit::Fahrenheit => c * 9.0 / 5.0 + 32.0,
        }
    }

    /// A temperature in this scale, in degrees Celsius.
    pub(crate) fn to_celsius(self, t: f64) -> f64 {
        match self {
            TempUnit::Celsius => t,
            TempUnit::Fahrenheit => (t - 32.0) * 5.0 / 9.0,
        }
    }

    /// `c` degrees Celsius written in this scale, with one decimal at most:
    /// "27 °C", "80.6 °F".
    pub(crate) fn show(self, c: f64) -> String {
        let t = (self.in_unit(c) * 10.0).round() / 10.0;
        format!("{t} {}", self.symbol())
    }
}

/// How large the menu bar, its menus and the toolbar are drawn, compared with
/// the rest of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum BarSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl BarSize {
    pub(crate) const ALL: [BarSize; 3] = [BarSize::Small, BarSize::Medium, BarSize::Large];

    /// What their text and buttons are multiplied by, on top of the text size.
    pub(crate) fn factor(self) -> f32 {
        match self {
            BarSize::Small => 1.0,
            BarSize::Medium => 1.35,
            BarSize::Large => 1.7,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            BarSize::Small => "Small",
            BarSize::Medium => "Medium",
            BarSize::Large => "Large",
        }
    }
}

/// How large the whole interface is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum TextSize {
    #[default]
    Normal,
    Large,
    ExtraLarge,
    Huge,
}

impl TextSize {
    pub(crate) const ALL: [TextSize; 4] = [
        TextSize::Normal,
        TextSize::Large,
        TextSize::ExtraLarge,
        TextSize::Huge,
    ];

    /// What everything is multiplied by.
    pub(crate) fn factor(self) -> f32 {
        match self {
            TextSize::Normal => 1.0,
            TextSize::Large => 1.25,
            TextSize::ExtraLarge => 1.5,
            TextSize::Huge => 2.0,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            TextSize::Normal => "Normal",
            TextSize::Large => "Large",
            TextSize::ExtraLarge => "Extra large",
            TextSize::Huge => "Huge",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub theme: Theme,
    pub text_size: TextSize,
    pub bar_size: BarSize,
    /// The scale temperatures are shown in.
    pub temperature_unit: TempUnit,
    /// How Layout circuit redraws a circuit.
    pub layout: dunbrec_io::tidy::Options,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
    /// Project folders, most recent first.
    pub recent_projects: Vec<PathBuf>,
    /// Where the last new project was put.
    pub project_location: Option<PathBuf>,
    /// The user does not want a new project in a folder of its own.
    pub no_project_folder: bool,
    /// The user does not want the overview map of the schematic.
    pub no_overview_map: bool,
    /// Whether the welcome tour has been shown. `None` until it is known:
    /// settings saved before the tour existed say nothing, and what the user
    /// has done since tells whether it is wanted. Preferences sets `Some(false)`
    /// to see it again at the next start.
    pub tour_seen: Option<bool>,
    /// The parts the user made from SPICE subcircuits, oldest first.
    pub my_parts: Vec<std::sync::Arc<dunbrec_core::subcircuit::Subcircuit>>,
    /// The supplier, currency and unit prices of the parts list.
    pub costing: crate::bom::Costing,
    /// The language model behind the Assistant panel.
    pub ai: crate::ai::AiSettings,
    /// How the quizzes have gone.
    pub quiz_progress: crate::quiz::Progress,
}

/// One setting of `$text`, read by itself: `None` if it is not there or this
/// version cannot read it. The others are passed over.
macro_rules! one {
    ($text:expr, $name:ident) => {{
        #[derive(Deserialize)]
        struct One<T> {
            $name: T,
        }
        ron::from_str::<One<_>>($text).ok().map(|one| one.$name)
    }};
    ($text:expr, ai . $name:ident) => {{
        #[derive(Deserialize)]
        struct Ai<T> {
            $name: T,
        }
        #[derive(Deserialize)]
        struct One<T> {
            ai: Ai<T>,
        }
        ron::from_str::<One<_>>($text).ok().map(|one| one.ai.$name)
    }};
}

/// Replace `$setting` with the value in `$text`, if it can be read.
macro_rules! keep {
    ($setting:expr, $($from:tt)*) => {
        if let Some(value) = one!($($from)*) {
            $setting = value;
        }
    };
}

impl Settings {
    /// The settings in `text`, as they were stored. A value this version does
    /// not know (a choice a newer Dunbrec saved, say) costs that setting
    /// alone, which starts at its default; the others are kept.
    pub(crate) fn load(text: &str) -> Settings {
        if let Ok(all) = ron::from_str(text) {
            return all;
        }
        let mut s = Settings::default();
        keep!(s.theme, text, theme);
        keep!(s.text_size, text, text_size);
        keep!(s.bar_size, text, bar_size);
        keep!(s.temperature_unit, text, temperature_unit);
        keep!(s.layout, text, layout);
        keep!(s.recent, text, recent);
        keep!(s.recent_projects, text, recent_projects);
        keep!(s.project_location, text, project_location);
        keep!(s.no_project_folder, text, no_project_folder);
        keep!(s.no_overview_map, text, no_overview_map);
        keep!(s.tour_seen, text, tour_seen);
        keep!(s.costing, text, costing);
        keep!(s.my_parts, text, my_parts);
        keep!(s.quiz_progress, text, quiz_progress);
        keep!(s.ai.provider, text, ai.provider);
        keep!(s.ai.ollama_url, text, ai.ollama_url);
        keep!(s.ai.ollama_model, text, ai.ollama_model);
        keep!(s.ai.ollama_context, text, ai.ollama_context);
        keep!(s.ai.claude_model, text, ai.claude_model);
        keep!(s.ai.claude_code_model, text, ai.claude_code_model);
        s
    }

    /// Put `path` at the top of the recent-files list.
    pub(crate) fn remember(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_LIMIT);
    }

    pub(crate) fn forget(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
    }

    /// Where a new project is offered to go: where the last one was put,
    /// else beside the folder of the latest project, else the user's
    /// documents; empty if none of those is there.
    pub(crate) fn new_project_location(&self) -> PathBuf {
        let beside_latest = self
            .recent_projects
            .first()
            .and_then(|file| file.parent()?.parent())
            .map(Path::to_path_buf);
        let documents = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(|home| PathBuf::from(home).join("Documents"));
        [self.project_location.clone(), beside_latest, documents]
            .into_iter()
            .flatten()
            .find(|folder| folder.is_dir())
            .unwrap_or_default()
    }

    /// Put the project folder `path` at the top of the recent projects.
    pub(crate) fn remember_project(&mut self, path: &Path) {
        self.recent_projects.retain(|p| p != path);
        self.recent_projects.insert(0, path.to_path_buf());
        self.recent_projects.truncate(RECENT_PROJECT_LIMIT);
    }

    /// Empty the recent-files list.
    pub(crate) fn clear_recent(&mut self) {
        self.recent.clear();
    }

    /// Empty the recent-projects list (the open project stays open).
    pub(crate) fn clear_recent_projects(&mut self) {
        self.recent_projects.clear();
    }

    pub(crate) fn forget_project(&mut self, path: &Path) {
        self.recent_projects.retain(|p| p != path);
    }

    /// A project file was renamed: its entry in the list follows it.
    pub(crate) fn rename_project(&mut self, from: &Path, to: &Path) {
        for p in &mut self.recent_projects {
            if p == from {
                *p = to.to_path_buf();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn temperatures_convert_between_the_scales_and_say_so_with_a_decimal_at_most() {
        use super::TempUnit::{Celsius, Fahrenheit};
        assert_eq!(Fahrenheit.in_unit(0.0), 32.0);
        assert_eq!(Fahrenheit.in_unit(100.0), 212.0);
        assert_eq!(Fahrenheit.in_unit(-40.0), -40.0);
        assert!((Fahrenheit.to_celsius(80.6) - 27.0).abs() < 1e-9);
        assert_eq!(Celsius.in_unit(27.0), 27.0);
        assert_eq!(Celsius.show(27.0), "27 °C");
        assert_eq!(Fahrenheit.show(27.0), "80.6 °F");
        assert_eq!(Fahrenheit.show(0.0), "32 °F");
    }

    #[test]
    fn the_layout_style_is_kept_and_an_old_file_has_the_usual_one() {
        use dunbrec_io::tidy::{Flow, Labels, Options};
        let mut s = Settings::default();
        assert_eq!(s.layout, Options::default());
        s.layout = Options {
            flow: Flow::TopToBottom,
            labels: Labels::None,
        };
        let text = ron::to_string(&s).unwrap();
        assert_eq!(Settings::load(&text).layout, s.layout);
        assert_eq!(Settings::load("(theme: Dark)").layout, Options::default());
    }

    #[test]
    fn the_temperature_scale_is_kept_and_an_old_file_has_celsius() {
        let mut s = Settings::default();
        assert_eq!(s.temperature_unit, TempUnit::Celsius);
        s.temperature_unit = TempUnit::Fahrenheit;
        let text = ron::to_string(&s).unwrap();
        assert_eq!(Settings::load(&text).temperature_unit, TempUnit::Fahrenheit);
        assert_eq!(
            Settings::load("(theme: Dark)").temperature_unit,
            TempUnit::Celsius
        );
    }

    use super::*;

    #[test]
    fn recent_files_are_unique_and_limited() {
        let mut s = Settings::default();
        for i in 0..12 {
            s.remember(Path::new(&format!("f{i}.dbr")));
        }
        s.remember(Path::new("f5.dbr"));
        assert_eq!(s.recent.len(), RECENT_LIMIT);
        assert_eq!(s.recent[0], PathBuf::from("f5.dbr"));
        assert_eq!(
            s.recent
                .iter()
                .filter(|p| p.as_path() == Path::new("f5.dbr"))
                .count(),
            1
        );
        s.forget(Path::new("f5.dbr"));
        assert!(!s.recent.contains(&PathBuf::from("f5.dbr")));
    }

    #[test]
    fn recent_projects_are_remembered_and_forgotten() {
        let mut s = Settings::default();
        s.remember_project(Path::new("a"));
        s.remember_project(Path::new("b"));
        s.remember_project(Path::new("a"));
        assert_eq!(s.recent_projects, [PathBuf::from("a"), PathBuf::from("b")]);
        s.forget_project(Path::new("a"));
        assert_eq!(s.recent_projects, [PathBuf::from("b")]);
        s.rename_project(Path::new("b"), Path::new("b2"));
        assert_eq!(s.recent_projects, [PathBuf::from("b2")]);
        s.rename_project(Path::new("b2"), Path::new("b"));
        s.remember_project(Path::new("c"));
        s.clear_recent_projects();
        assert!(s.recent_projects.is_empty());
        for i in 0..RECENT_PROJECT_LIMIT + 5 {
            s.remember_project(Path::new(&format!("p{i}")));
        }
        assert_eq!(s.recent_projects.len(), RECENT_PROJECT_LIMIT);
        assert_eq!(
            s.recent_projects[0],
            PathBuf::from(format!("p{}", RECENT_PROJECT_LIMIT + 4))
        );
        s.clear_recent_projects();
        s.remember(Path::new("f.dbr"));
        s.clear_recent();
        assert!(s.recent.is_empty());
    }

    #[test]
    fn settings_saved_when_the_last_project_was_reopened_still_load() {
        // Older versions kept the open project here and reopened it at
        // startup; that is gone, and the old entry is simply ignored.
        let s: Settings = ron::from_str(r#"(theme: Dark, project: Some("old.dbrproj"))"#).unwrap();
        assert_eq!(s.theme, Theme::Dark);
    }

    #[test]
    fn old_or_partial_settings_still_load() {
        let s: Settings = ron::from_str("(theme: Dark)").unwrap();
        assert_eq!(s.theme, Theme::Dark);
        assert_eq!(s.text_size, TextSize::Normal);
        assert!(s.recent.is_empty());
    }

    #[test]
    fn a_value_from_a_newer_version_costs_only_that_setting() {
        // Every setting changed from its default, stored as eframe does.
        let mut mine = Settings {
            theme: Theme::Dark,
            text_size: TextSize::Huge,
            bar_size: BarSize::Large,
            ..Settings::default()
        };
        mine.remember(Path::new("a (1).dbr"));
        mine.remember_project(Path::new(r#"C:\My "work"\p"#));
        mine.project_location = Some(PathBuf::from("projects"));
        mine.no_project_folder = true;
        mine.tour_seen = Some(false);
        mine.ai.provider = crate::ai::Provider::Claude;
        mine.ai.ollama_url = "http://other:11434".into();
        mine.ai.ollama_model = "m".into();
        mine.ai.ollama_context = 4096;
        mine.ai.claude_model = "c".into();
        mine.ai.claude_code_model = "opus".into();
        let stored = ron::ser::to_string(&mine).unwrap();
        assert_eq!(Settings::load(&stored), mine);

        let newer = |old: &str, new: &str| {
            assert!(stored.contains(old), "{stored}");
            stored.replace(old, new)
        };
        // An unknown theme: it alone goes back to the default.
        let loaded = Settings::load(&newer("theme:Dark", "theme:Sepia"));
        let expected = Settings {
            theme: Theme::System,
            ..mine.clone()
        };
        assert_eq!(loaded, expected);
        // An unknown provider, even one holding values: the rest of the
        // assistant's settings stay.
        for provider in ["provider:Elsewhere", "provider:Elsewhere(url:\"x\")"] {
            let loaded = Settings::load(&newer("provider:Claude", provider));
            let mut expected = mine.clone();
            expected.ai.provider = Default::default();
            assert_eq!(loaded, expected, "{provider}");
        }
        // Two at once.
        let both = newer("bar_size:Large", "bar_size:Enormous").replace("Huge", "Vast");
        let loaded = Settings::load(&both);
        let expected = Settings {
            bar_size: BarSize::default(),
            text_size: TextSize::default(),
            ..mine.clone()
        };
        assert_eq!(loaded, expected);
        // Text that is nothing of the kind gives the defaults.
        assert_eq!(Settings::load("garbage"), Settings::default());
    }

    #[test]
    fn a_new_project_is_offered_a_place_that_exists() {
        let dir = std::env::temp_dir().join(format!("dunbrec-place-{}", std::process::id()));
        let own = dir.join("Amp");
        std::fs::create_dir_all(&own).unwrap();
        let mut s = Settings::default();
        // Beside the folder of the latest project.
        s.remember_project(&own.join("Amp.dbrproj"));
        assert_eq!(s.new_project_location(), dir);
        // Where the last one was put, while that is there.
        s.project_location = Some(own.clone());
        assert_eq!(s.new_project_location(), own);
        s.project_location = Some(dir.join("gone"));
        assert_eq!(s.new_project_location(), dir);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn menu_and_toolbar_sizes_grow_from_the_plain_one() {
        let factors: Vec<f32> = BarSize::ALL.iter().map(|b| b.factor()).collect();
        assert_eq!(factors[0], 1.0);
        assert!(factors.windows(2).all(|w| w[0] < w[1]));
        // Settings saved before there was a choice get the middle one.
        let s: Settings = ron::from_str("(text_size: Large)").unwrap();
        assert_eq!(s.bar_size, BarSize::Medium);
        let s: Settings = ron::from_str("(bar_size: Large)").unwrap();
        assert_eq!(s.bar_size, BarSize::Large);
    }

    #[test]
    fn text_sizes_grow_in_steps() {
        let factors: Vec<f32> = TextSize::ALL.iter().map(|t| t.factor()).collect();
        assert_eq!(factors[0], 1.0);
        assert!(factors.windows(2).all(|w| w[0] < w[1]));
        let s: Settings = ron::from_str("(text_size: ExtraLarge)").unwrap();
        assert_eq!(s.text_size, TextSize::ExtraLarge);
    }
}
