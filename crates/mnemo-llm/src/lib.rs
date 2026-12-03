//! Provider abstraction for multiple AI backends. (Stub for Milestone 0.)

use serde::{Deserialize, Serialize};

/// Roles a model can be assigned to (see PLAN.md §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Tutor,
    Planner,
    Examiner,
    Extractor,
    Illustrator,
    PartChat,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ProviderId(pub String);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_ids_compare() {
        assert_eq!(ProviderId("a".into()), ProviderId("a".into()));
        assert_ne!(Role::Tutor, Role::PartChat);
    }
}
