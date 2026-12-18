//! What the user has done in the quizzes, kept with their settings: how each kind of question has
//! gone, and the run of questions solved. Questions of the kinds that go worst come up more often.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Kind, Rng};

/// How one kind of question has gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Topic {
    /// Questions finished: solved, or given up on.
    pub tried: u32,
    /// Of those, solved.
    pub solved: u32,
    /// Of those, solved at the first try and without a hint.
    pub clean: u32,
}

impl Topic {
    /// How much to favour this kind: 1 for one that always goes well, up to 4 for one that never
    /// does, and 2.5 for one not tried yet.
    pub(crate) fn weight(&self) -> f64 {
        let clean = (f64::from(self.clean) + 1.0) / (f64::from(self.tried) + 2.0);
        1.0 + 3.0 * (1.0 - clean)
    }

    /// How well this kind is going, from 0 (not tried, or never going well) to 1.
    pub(crate) fn mastery(&self) -> f64 {
        if self.tried == 0 {
            0.0
        } else {
            (f64::from(self.clean) + 1.0) / (f64::from(self.tried) + 2.0)
        }
    }

    /// Tried enough, and not going well.
    pub(crate) fn needs_practice(&self) -> bool {
        self.tried >= 3 && self.weight() >= 2.2
    }
}

/// The quizzes' progress.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Progress {
    /// Questions solved in a row, without giving up on one.
    pub streak: u32,
    /// The longest streak so far.
    pub best: u32,
    /// By the kind's name for the screenshots, which does not change.
    topics: BTreeMap<String, Topic>,
}

impl Progress {
    pub(crate) fn topic(&self, kind: Kind) -> Topic {
        self.topics.get(kind.slug()).copied().unwrap_or_default()
    }

    /// A question of `kind` was solved. `clean` if at the first try and with no hint.
    pub(crate) fn solved(&mut self, kind: Kind, clean: bool) {
        let topic = self.topics.entry(kind.slug().to_owned()).or_default();
        topic.tried += 1;
        topic.solved += 1;
        topic.clean += u32::from(clean);
        self.streak += 1;
        self.best = self.best.max(self.streak);
    }

    /// A question of `kind` was given up on, by showing the working or going on to another.
    pub(crate) fn gave_up(&mut self, kind: Kind) {
        self.topics.entry(kind.slug().to_owned()).or_default().tried += 1;
        self.streak = 0;
    }

    /// How well all the kinds are going together, from 0 to 1: a kind not tried counts as 0.
    pub(crate) fn overall(&self) -> f64 {
        let total: f64 = Kind::ALL.iter().map(|k| self.topic(*k).mastery()).sum();
        total / Kind::ALL.len() as f64
    }

    /// Forget everything.
    pub(crate) fn reset(&mut self) {
        *self = Progress::default();
    }

    /// A kind to ask next, chosen at random with the ones going worst the likelier.
    pub(crate) fn pick(&self, rng: &mut Rng) -> Kind {
        let weights: Vec<f64> = Kind::ALL.iter().map(|k| self.topic(*k).weight()).collect();
        let total: f64 = weights.iter().sum();
        let mut at = (rng.next() >> 11) as f64 / (1u64 << 53) as f64 * total;
        for (kind, weight) in Kind::ALL.iter().zip(&weights) {
            if at < *weight {
                return *kind;
            }
            at -= weight;
        }
        Kind::ALL[Kind::ALL.len() - 1]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_streak_grows_with_solving_and_ends_with_giving_up() {
        let mut p = Progress::default();
        p.solved(Kind::Divider, true);
        p.solved(Kind::Divider, false);
        p.solved(Kind::LedCurrent, true);
        assert_eq!((p.streak, p.best), (3, 3));
        p.gave_up(Kind::Divider);
        assert_eq!((p.streak, p.best), (0, 3));
        p.solved(Kind::Divider, true);
        assert_eq!((p.streak, p.best), (1, 3));
        let t = p.topic(Kind::Divider);
        assert_eq!((t.tried, t.solved, t.clean), (4, 3, 2));
    }

    #[test]
    fn the_kinds_that_go_badly_are_favoured() {
        let mut p = Progress::default();
        for _ in 0..8 {
            p.solved(Kind::Divider, true);
            p.gave_up(Kind::BranchCurrent);
        }
        assert!(p.topic(Kind::BranchCurrent).needs_practice());
        assert!(!p.topic(Kind::Divider).needs_practice());
        assert!(p.topic(Kind::BranchCurrent).weight() > p.topic(Kind::Divider).weight() * 2.0);
        let mut rng = Rng::new(9);
        let (mut branch, mut divider) = (0, 0);
        for _ in 0..2000 {
            match p.pick(&mut rng) {
                Kind::BranchCurrent => branch += 1,
                Kind::Divider => divider += 1,
                _ => {}
            }
        }
        assert!(branch > divider * 2, "{branch} against {divider}");
    }

    #[test]
    fn the_overall_gauge_starts_empty_and_fills_as_kinds_go_well() {
        let mut p = Progress::default();
        assert!(p.overall().abs() < 1e-12);
        let mut last = 0.0;
        for kind in Kind::ALL {
            for _ in 0..5 {
                p.solved(kind, true);
            }
            let now = p.overall();
            assert!(now > last && now <= 1.0);
            last = now;
        }
        assert!(last > 0.8);
    }

    #[test]
    fn progress_is_kept_and_read_back() {
        let mut p = Progress::default();
        p.solved(Kind::DiodeDrop, true);
        let text = ron::to_string(&p).unwrap();
        assert_eq!(ron::from_str::<Progress>(&text).unwrap(), p);
        // From settings saved before there was any, or with something unknown in it.
        assert_eq!(
            ron::from_str::<Progress>("()").unwrap(),
            Progress::default()
        );
    }
}
