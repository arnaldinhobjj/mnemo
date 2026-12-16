//! The tutor's character (to-do item 14): the tone Mnemo takes in one project, and the
//! speaking voice it uses there. Tone only: every teaching rule, check and fenced block stays
//! the same whichever character is picked, and none of them may shame the learner.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Character {
    /// Mnemo's usual tone; adds nothing to the prompt.
    #[default]
    Warm,
    Calm,
    Upbeat,
    Strict,
    Playful,
}

impl Character {
    pub const ALL: [Character; 5] = [
        Character::Warm,
        Character::Calm,
        Character::Upbeat,
        Character::Strict,
        Character::Playful,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Character::Warm => "Warm",
            Character::Calm => "Calm",
            Character::Upbeat => "Upbeat",
            Character::Strict => "Strict",
            Character::Playful => "Playful",
        }
    }

    /// One line for the picker.
    pub fn blurb(self) -> &'static str {
        match self {
            Character::Warm => "Friendly and clear: Mnemo's usual way.",
            Character::Calm => "Gentle and even, for subjects that feel hard.",
            Character::Upbeat => "Lively and encouraging, cheers real progress.",
            Character::Strict => "Brief and demanding, like a good coach.",
            Character::Playful => "Light humour and vivid examples.",
        }
    }

    /// The tone rule added to the context; empty for the usual tone.
    pub fn rule(self) -> &'static str {
        match self {
            Character::Warm => "",
            Character::Calm => {
                "Tone for this project: calm. Speak gently and at an even pace, in short \
                 sentences without exclamation marks. When something is hard, say so plainly \
                 and reassure the learner that it is normal to find it hard."
            }
            Character::Upbeat => {
                "Tone for this project: upbeat. Be lively and encouraging, with the odd \
                 exclamation. Celebrate real progress by naming exactly what the learner did \
                 well; never give empty praise."
            }
            Character::Strict => {
                "Tone for this project: strict, like a demanding coach. Be brief, skip small \
                 talk, name each mistake plainly and expect another try; praise only real \
                 progress. Never mock or shame the learner."
            }
            Character::Playful => {
                "Tone for this project: playful. Use light humour, vivid comparisons and the \
                 odd pun, as long as every fact stays exact and the jokes never get in the \
                 way of the lesson."
            }
        }
    }
}

/// The context line for a project's character: its tone rule, and a reminder that only the
/// tone changes. Empty for the usual tone.
pub fn context(c: Character) -> String {
    if c.rule().is_empty() {
        return String::new();
    }
    format!(
        "{} This changes only how you sound: every teaching rule and fenced block works as \
         usual.",
        c.rule()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usual_tone_adds_nothing_and_others_keep_the_rules() {
        assert!(context(Character::Warm).is_empty());
        for c in &Character::ALL[1..] {
            let line = context(*c);
            assert!(line.contains("Tone for this project"), "{line}");
            assert!(line.contains("every teaching rule"), "{line}");
        }
        assert!(Character::Strict.rule().contains("Never mock or shame"));
    }

    #[test]
    fn stored_as_kebab_case_and_defaults_to_warm() {
        assert_eq!(
            serde_json::to_string(&Character::Upbeat).unwrap(),
            "\"upbeat\""
        );
        let c: Character = serde_json::from_str("\"strict\"").unwrap();
        assert_eq!(c, Character::Strict);
        assert_eq!(Character::default(), Character::Warm);
    }
}
