//! Orchestrator crate: sessions, lesson engine, event bus. (Stub for Milestone 0.)

pub mod activity;
pub mod project;

use serde::{Deserialize, Serialize};

/// How deep the user wants to go on a concept (see PLAN.md §5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Depth {
    Glance = 1,
    Overview,
    Working,
    Deep,
    Mastery,
}

impl Depth {
    /// Rough number of memory-palace loci a lesson at this depth targets.
    pub fn target_loci(self) -> std::ops::RangeInclusive<u32> {
        match self {
            Depth::Glance => 1..=2,
            Depth::Overview => 4..=6,
            Depth::Working => 8..=12,
            Depth::Deep => 12..=30,
            Depth::Mastery => 20..=60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_is_ordered() {
        assert!(Depth::Glance < Depth::Mastery);
        assert!(Depth::Working.target_loci().start() > Depth::Overview.target_loci().end());
    }
}
