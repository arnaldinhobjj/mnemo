//! Quick match (to-do item 31): a short timed round pairing memory cards' fronts with their
//! backs, as a low-stakes warm-up. Matching asks the learner to recognise an answer, not to
//! recall it, so a round never moves a card's review date; the reviews still come from
//! recalling. Cards due now come first, then the rest of the pack.

use crate::checks::{Check, Deck};

/// Pairs in one round.
pub const PAIRS: usize = 6;
/// Fewest pairs worth a round.
pub const MIN_PAIRS: usize = 3;
/// Longest side of a tile's text.
const MAX_CHARS: usize = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

/// What a pick did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// One tile is chosen, waiting for its partner.
    Picked,
    Matched,
    Missed,
    /// A matched tile, or the round is over.
    Nothing,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    /// (front, back) of each pair.
    pub pairs: Vec<(String, String)>,
    /// The order the backs are shown in: `backs[k]` is a pair index.
    pub backs: Vec<usize>,
    pub matched: Vec<bool>,
    /// The tile picked first, waiting for its partner.
    pub picked: Option<(Side, usize)>,
    /// The two tiles of the last miss (front pair, back pair), shown until the next pick.
    pub missed: Option<(usize, usize)>,
    pub misses: u32,
    /// The pack the cards came from (`None` for every pack).
    pub pack: Option<String>,
    /// Seconds since the epoch at the start and the end.
    pub started: u64,
    pub finished: Option<u64>,
}

impl Round {
    /// A round from `deck`'s memory cards (in `pack` when given), due ones first; `None`
    /// with fewer than [`MIN_PAIRS`] usable cards. `seed` shuffles the backs.
    pub fn new(deck: &Deck, pack: Option<&str>, now: u64, seed: u64) -> Option<Round> {
        let mut order: Vec<usize> = deck.due(now, usize::MAX);
        let mut rest: Vec<usize> = (0..deck.cards.len())
            .filter(|i| !order.contains(i))
            .collect();
        // The longest-unseen of the rest next.
        rest.sort_by_key(|&i| (deck.cards[i].recall.due, i));
        order.extend(rest);
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut taken: Vec<usize> = Vec::new();
        for i in order {
            // Two cloze cards from one sentence would show each other's answer.
            if taken.iter().any(|&t| deck.siblings(t, i)) {
                continue;
            }
            if pack.is_some_and(|p| !crate::flash::same_pack(deck.pack_of(i), p)) {
                continue;
            }
            let Check::Flash(f) = &deck.cards[i].check else {
                continue;
            };
            let (front, back) = (short(&f.front), short(&f.back));
            if front.is_empty()
                || back.is_empty()
                || pairs
                    .iter()
                    .any(|(a, b)| a.eq_ignore_ascii_case(&front) || b.eq_ignore_ascii_case(&back))
            {
                continue;
            }
            pairs.push((front, back));
            taken.push(i);
            if pairs.len() == PAIRS {
                break;
            }
        }
        if pairs.len() < MIN_PAIRS {
            return None;
        }
        let n = pairs.len();
        Some(Round {
            backs: shuffle(n, seed),
            matched: vec![false; n],
            pairs,
            picked: None,
            missed: None,
            misses: 0,
            pack: pack.map(str::to_string),
            started: now,
            finished: None,
        })
    }

    /// Picks a tile: the front of pair `i`, or the back shown at place `k` (as a pair
    /// index, `backs[k]`).
    pub fn pick(&mut self, side: Side, pair: usize, now: u64) -> Outcome {
        if self.finished.is_some() || self.matched.get(pair).copied().unwrap_or(true) {
            return Outcome::Nothing;
        }
        self.missed = None;
        match self.picked {
            None => {
                self.picked = Some((side, pair));
                Outcome::Picked
            }
            Some((s, p)) if s == side => {
                // Another tile on the same side: that one is picked instead.
                self.picked = if p == pair { None } else { Some((side, pair)) };
                Outcome::Picked
            }
            Some((_, p)) => {
                self.picked = None;
                if p == pair {
                    self.matched[pair] = true;
                    if self.matched.iter().all(|m| *m) {
                        self.finished = Some(now.max(self.started));
                    }
                    Outcome::Matched
                } else {
                    self.misses += 1;
                    self.missed = Some(match side {
                        Side::Back => (p, pair),
                        Side::Front => (pair, p),
                    });
                    Outcome::Missed
                }
            }
        }
    }

    pub fn left(&self) -> usize {
        self.matched.iter().filter(|m| !**m).count()
    }

    /// Seconds taken, so far or in all.
    pub fn seconds(&self, now: u64) -> u64 {
        self.finished.unwrap_or(now).saturating_sub(self.started)
    }

    /// How the round went, once it is over.
    pub fn result(&self) -> String {
        let n = self.pairs.len();
        let misses = match self.misses {
            0 => "no misses".to_string(),
            1 => "1 miss".to_string(),
            m => format!("{m} misses"),
        };
        format!(
            "Matched {n} pairs in {}, with {misses}.",
            clock(self.seconds(self.finished.unwrap_or(self.started)))
        )
    }
}

/// `m:ss` for a time in seconds.
pub fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn short(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= MAX_CHARS {
        one
    } else {
        let cut: String = one.chars().take(MAX_CHARS - 1).collect();
        format!("{}…", cut.trim_end())
    }
}

/// `0..n` shuffled by `seed` (a small linear congruential generator, so a round can be
/// rebuilt in tests), never left in its starting order when `n > 1`.
fn shuffle(n: usize, seed: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    let mut s = seed | 1;
    for i in (1..n).rev() {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = (s >> 33) as usize % (i + 1);
        v.swap(i, j);
    }
    if n > 1 && v.iter().enumerate().all(|(i, x)| i == *x) {
        v.rotate_left(1);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::Flash;

    fn deck(n: usize) -> Deck {
        let mut d = Deck::default();
        for i in 0..n {
            let f = Flash::new(&format!("Front {i}"), &format!("Back {i}"), "", None)
                .unwrap()
                .in_pack(if i % 2 == 0 { "Even" } else { "Odd" });
            d.add_card(f, None, "", 100, 100);
        }
        d
    }

    #[test]
    fn a_round_takes_up_to_six_pairs_and_needs_three() {
        let r = Round::new(&deck(10), None, 100, 7).unwrap();
        assert_eq!(r.pairs.len(), PAIRS);
        let mut sorted = r.backs.clone();
        sorted.sort();
        assert_eq!(sorted, (0..PAIRS).collect::<Vec<_>>());
        assert_ne!(
            r.backs,
            (0..PAIRS).collect::<Vec<_>>(),
            "backs are shuffled"
        );
        let odd = Round::new(&deck(10), Some("Odd"), 100, 7).unwrap();
        assert!(odd
            .pairs
            .iter()
            .all(|(f, _)| { f.trim_start_matches("Front ").parse::<usize>().unwrap() % 2 == 1 }));
        assert!(Round::new(&deck(2), None, 100, 7).is_none());
        assert!(Round::new(&deck(5), Some("Odd"), 100, 7).is_none());
    }

    #[test]
    fn picks_match_miss_and_finish() {
        let mut r = Round::new(&deck(3), None, 100, 3).unwrap();
        assert_eq!(r.pick(Side::Front, 0, 101), Outcome::Picked);
        assert_eq!(r.pick(Side::Back, 1, 102), Outcome::Missed);
        assert_eq!(r.missed, Some((0, 1)));
        assert_eq!(r.misses, 1);
        assert_eq!(r.pick(Side::Back, 0, 103), Outcome::Picked);
        assert_eq!(r.missed, None);
        assert_eq!(r.pick(Side::Front, 0, 104), Outcome::Matched);
        assert_eq!(
            r.pick(Side::Front, 0, 104),
            Outcome::Nothing,
            "already matched"
        );
        r.pick(Side::Front, 1, 105);
        r.pick(Side::Back, 1, 106);
        r.pick(Side::Back, 2, 107);
        assert_eq!(r.pick(Side::Front, 2, 172), Outcome::Matched);
        assert_eq!(r.finished, Some(172));
        assert_eq!(r.left(), 0);
        assert_eq!(r.result(), "Matched 3 pairs in 1:12, with 1 miss.");
    }

    #[test]
    fn a_round_never_changes_the_cards() {
        let d = deck(4);
        let before = d.clone();
        let mut r = Round::new(&d, None, 100, 1).unwrap();
        for i in 0..r.pairs.len() {
            r.pick(Side::Front, i, 101);
            r.pick(Side::Back, i, 102);
        }
        assert!(r.finished.is_some());
        assert_eq!(d, before);
    }
}
