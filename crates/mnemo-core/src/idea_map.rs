//! The mind map: a subject's ideas laid out by what builds on what (the teaching notes'
//! `builds_on`), foundations on the left and the ideas resting on them to the right,
//! coloured by how well each is known. Ideas named as foundations but never taught show as
//! "not yet", so the gaps under what is being learned can be seen.

use crate::mastery::{Concepts, Status};

/// Most ideas on one map, so it stays readable.
pub const MAX_NODES: usize = 60;

/// One idea on the map.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub name: String,
    /// `None` for a foundation that was never taught.
    pub status: Option<Status>,
    /// The column, from 0 (foundations).
    pub layer: usize,
    /// The place in its column, from 0 at the top.
    pub row: usize,
}

/// The map: its ideas, and the links from a foundation to an idea built on it (indices
/// into `nodes`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Map {
    pub nodes: Vec<Node>,
    pub edges: Vec<(usize, usize)>,
}

impl Map {
    pub fn layers(&self) -> usize {
        self.nodes.iter().map(|n| n.layer + 1).max().unwrap_or(0)
    }

    /// The most ideas in one column.
    pub fn tallest(&self) -> usize {
        (0..self.layers())
            .map(|l| self.nodes.iter().filter(|n| n.layer == l).count())
            .max()
            .unwrap_or(0)
    }
}

/// The ideas being put on a map, each once.
#[derive(Default)]
struct Gather {
    names: Vec<String>,
    status: Vec<Option<Status>>,
    parents: Vec<Vec<String>>,
}

impl Gather {
    fn index(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| key(n) == key(name))
    }

    /// Adds an idea, or fills in one added as a gap now that it turns out to be taught.
    fn add(&mut self, name: &str, status: Option<Status>, parents: Vec<String>) {
        match self.index(name) {
            Some(i) => {
                if status.is_some() && self.status[i].is_none() {
                    self.status[i] = status;
                    self.parents[i] = parents;
                }
            }
            None => {
                self.names.push(name.to_string());
                self.status.push(status);
                self.parents.push(parents);
            }
        }
    }
}

fn key(name: &str) -> String {
    name.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The map of `subject`'s ideas (every idea when `None`), with the foundations they name.
pub fn build(concepts: &Concepts, subject: Option<&str>) -> Map {
    let wanted = |c: &crate::mastery::Concept| match subject {
        None => true,
        Some(s) => concepts.subject_of(c).map(key) == Some(key(s)),
    };
    let mut g = Gather::default();
    let mut picked: Vec<&crate::mastery::Concept> = concepts
        .by_recent()
        .into_iter()
        .filter(|c| wanted(c))
        .collect();
    picked.truncate(MAX_NODES);
    for c in &picked {
        g.add(&c.name, Some(c.status()), c.builds_on.clone());
    }
    // The foundations they name: taught ones with their status, the rest as gaps.
    for c in &picked {
        for b in &c.builds_on {
            if g.names.len() >= MAX_NODES && g.index(b).is_none() {
                continue;
            }
            match concepts.get(b) {
                Some(k) => g.add(b, Some(k.status()), k.builds_on.clone()),
                None => g.add(b, None, Vec::new()),
            }
        }
    }
    let Gather {
        names,
        status,
        parents,
    } = g;
    let n = names.len();
    let index = |name: &str| names.iter().position(|x| key(x) == key(name));
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (child, ps) in parents.iter().enumerate() {
        for p in ps {
            if let Some(parent) = index(p) {
                if parent != child && !edges.contains(&(parent, child)) {
                    edges.push((parent, child));
                }
            }
        }
    }
    // Columns: the longest chain of foundations under each idea (a cycle stops at n).
    let mut layer = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for &(p, c) in &edges {
            if layer[c] < layer[p] + 1 && layer[p] + 1 < n {
                layer[c] = layer[p] + 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    // Rows: by name first, then a few sweeps placing each idea near the middle of its
    // neighbours in the column before (left to right) or after (right to left), which
    // untangles most crossings.
    let layers = layer.iter().copied().max().map_or(0, |m| m + 1);
    let mut row = vec![0usize; n];
    for l in 0..layers {
        let mut here: Vec<usize> = (0..n).filter(|&i| layer[i] == l).collect();
        here.sort_by_key(|&i| key(&names[i]));
        for (r, &i) in here.iter().enumerate() {
            row[i] = r;
        }
    }
    let sweep = |row: &mut Vec<usize>, l: usize, from_left: bool| {
        let mut here: Vec<usize> = (0..n).filter(|&i| layer[i] == l).collect();
        let place = |i: usize| -> f64 {
            let near: Vec<f64> = edges
                .iter()
                .filter_map(|&(p, c)| match from_left {
                    true if c == i && layer[p] + 1 == l => Some(row[p] as f64),
                    false if p == i && layer[c] == l + 1 => Some(row[c] as f64),
                    _ => None,
                })
                .collect();
            if near.is_empty() {
                row[i] as f64
            } else {
                near.iter().sum::<f64>() / near.len() as f64
            }
        };
        here.sort_by(|&a, &b| {
            place(a)
                .total_cmp(&place(b))
                .then_with(|| row[a].cmp(&row[b]))
        });
        for (r, &i) in here.iter().enumerate() {
            row[i] = r;
        }
    };
    for _ in 0..3 {
        for l in 1..layers {
            sweep(&mut row, l, true);
        }
        for l in (0..layers.saturating_sub(1)).rev() {
            sweep(&mut row, l, false);
        }
    }
    Map {
        nodes: (0..n)
            .map(|i| Node {
                name: names[i].clone(),
                status: status[i],
                layer: layer[i],
                row: row[i],
            })
            .collect(),
        edges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mastery::Concept;

    fn concepts(list: &[(&str, &str, &[&str])]) -> Concepts {
        let mut all = Concepts::default();
        for (name, subject, builds) in list {
            let c: Concept = serde_json::from_value(serde_json::json!({
                "name": name, "first": 0, "last": 0, "subject": subject, "builds_on": builds
            }))
            .unwrap();
            all.concepts.insert(key(name), c);
        }
        all
    }

    #[test]
    fn foundations_come_first_and_untaught_ones_show_as_gaps() {
        let all = concepts(&[
            ("Valve timing", "Engines", &["Cams", "Four strokes"]),
            ("Cams", "Engines", &["Four strokes"]),
            ("Four strokes", "Engines", &[]),
            ("Overlap", "Engines", &["Valve timing", "Gas flow"]),
            ("Derivatives", "Maths", &[]),
        ]);
        let m = build(&all, Some("engines"));
        let at = |n: &str| m.nodes.iter().find(|x| x.name == n).unwrap();
        assert_eq!(at("Four strokes").layer, 0);
        assert_eq!(at("Cams").layer, 1);
        assert_eq!(at("Valve timing").layer, 2, "the longest chain under it");
        assert_eq!(at("Overlap").layer, 3);
        assert_eq!(at("Gas flow").status, None, "named, never taught");
        assert_eq!(at("Gas flow").layer, 0);
        assert!(
            m.nodes.iter().all(|n| n.name != "Derivatives"),
            "another subject"
        );
        assert_eq!(m.edges.len(), 5);
        assert_eq!(m.layers(), 4);
        let all_map = build(&all, None);
        assert_eq!(all_map.nodes.len(), 6);
    }

    #[test]
    fn a_loop_of_foundations_does_not_hang() {
        let all = concepts(&[("A", "S", &["B"]), ("B", "S", &["A"])]);
        let m = build(&all, None);
        assert_eq!(m.nodes.len(), 2);
        assert!(m.layers() <= 2);
    }
}
