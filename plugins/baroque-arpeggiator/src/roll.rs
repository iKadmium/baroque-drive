// SPDX-License-Identifier: GPL-3.0-only
use crate::engine::{LANES, Pattern, STEPS, Settings};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU64, Ordering};

pub type Cell = (usize, usize); // step, lane
#[derive(Clone, Copy, Serialize, Deserialize, Debug, PartialEq)]
pub struct Note {
    pub cell: Cell,
    pub len: usize,
    pub octave: i8,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(try_from = "Vec<Note>", into = "Vec<Note>")]
pub struct State {
    pub pattern: Box<Pattern>,
    pub revision: u64,
}
impl Default for State {
    fn default() -> Self {
        Self::new(Box::default())
    }
}
impl State {
    pub fn new(pattern: Box<Pattern>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self {
            pattern,
            revision: NEXT.fetch_add(1, Ordering::Relaxed),
        }
    }
}
impl From<State> for Vec<Note> {
    fn from(state: State) -> Self {
        notes(&state.pattern, STEPS, LANES).collect()
    }
}
impl TryFrom<Vec<Note>> for State {
    type Error = &'static str;
    fn try_from(events: Vec<Note>) -> Result<Self, Self::Error> {
        let mut pattern = Box::new(Pattern::empty());
        for Note {
            cell: (x, y),
            len,
            octave,
        } in events
        {
            if x >= STEPS
                || y >= LANES
                || len == 0
                || len > STEPS - x
                || !(-4..=4).contains(&octave)
                || (x..x + len).any(|step| pattern.at(y, step).is_some())
            {
                return Err("invalid or overlapping arpeggiator event");
            }
            pattern.write(y, x, x + len, Some(octave));
        }
        Ok(Self::new(pattern))
    }
}

pub fn notes(p: &Pattern, steps: usize, lanes: usize) -> impl Iterator<Item = Note> + '_ {
    (0..lanes).flat_map(move |y| {
        (0..steps).filter_map(move |x| {
            let (start, e) = p.at(y, x)?;
            (start == x).then_some(Note {
                cell: (x, y),
                len: e.length,
                octave: e.octave,
            })
        })
    })
}

#[derive(Clone, Default)]
pub struct Snapshot {
    pub pattern: Box<Pattern>,
    pub selected: Vec<Cell>,
}

#[derive(Default)]
pub struct Roll {
    pub current: Snapshot,
    pub cursor: usize,
    pub bounds: Settings,
    clipboard: Vec<Note>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl Roll {
    pub fn commit(&mut self, before: Snapshot) -> bool {
        if self.current.pattern == before.pattern {
            return false;
        }
        if self.undo.len() == 100 {
            self.undo.remove(0);
        }
        self.undo.push(before);
        self.redo.clear();
        true
    }
    pub fn history(&mut self, redo: bool) -> bool {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(previous) = from.pop() {
            to.push(std::mem::replace(&mut self.current, previous));
            self.trim();
            true
        } else {
            false
        }
    }
    pub fn trim(&mut self) {
        self.current
            .selected
            .retain(|&(x, y)| x < self.bounds.steps && y < self.bounds.lanes);
        self.cursor = self.cursor.min(self.bounds.steps);
    }
    pub fn select(&mut self, (x, y): Cell, (a, b): Cell) {
        self.current.selected = notes(&self.current.pattern, self.bounds.steps, self.bounds.lanes)
            .filter(|n| {
                n.cell.0 <= a.max(x)
                    && n.cell.0 + n.len > a.min(x)
                    && (y.min(b)..=y.max(b)).contains(&n.cell.1)
            })
            .map(|n| n.cell)
            .collect();
    }
    pub fn selection(&self) -> Vec<Note> {
        self.current
            .selected
            .iter()
            .filter_map(|&(x, y)| {
                let (start, e) = self.current.pattern.at(y, x)?;
                (start == x).then_some(Note {
                    cell: (x, y),
                    len: e.length,
                    octave: e.octave,
                })
            })
            .collect()
    }
    // Rewriting the suffix leaves the prefix intact, including its octave.
    pub fn split(&mut self, on_grid: bool) {
        for n in self.selection() {
            let (x, y) = n.cell;
            let end = x + n.len;
            for cut in x + 1..end {
                if on_grid || cut == self.cursor {
                    self.current.pattern.write(y, cut, end, Some(n.octave));
                    self.current.selected.push((cut, y));
                }
            }
        }
    }
    pub fn delete(&mut self) {
        for n in self.selection() {
            let (x, y) = n.cell;
            self.current.pattern.write(y, x, x + n.len, None);
        }
        self.current.selected.clear();
    }
    pub fn copy(&mut self) {
        if !self.current.selected.is_empty() {
            self.clipboard = self.selection();
        }
    }
    pub fn paste(&mut self) {
        let Some(first) = self.clipboard.iter().map(|n| n.cell.0).min() else {
            return;
        };
        let mut events = self.clipboard.clone();
        for n in &mut events {
            n.cell.0 = self.cursor + (n.cell.0 - first);
        }
        let end = events.iter().map(|n| n.cell.0 + n.len).max().unwrap();
        if end <= self.bounds.steps && events.iter().all(|n| n.cell.1 < self.bounds.lanes) {
            self.apply(events, true);
            self.cursor = end;
        }
    }
    pub fn apply(&mut self, mut events: Vec<Note>, duplicate: bool) {
        if !duplicate {
            self.delete();
        }
        events.sort_by_key(|n| n.cell);
        self.current.selected.clear();
        for n in events {
            let (x, y) = n.cell;
            self.current.pattern.write(y, x, x + n.len, Some(n.octave));
            self.current.selected.push(n.cell);
        }
        self.current.selected.dedup();
    }
    pub fn shift(&mut self, dx: isize, dy: isize, oct: i8, duplicate: bool) {
        let mut events = self.selection();
        for n in &mut events {
            let (x, y) = n.cell;
            let Some(a) = x.checked_add_signed(dx) else {
                return;
            };
            let Some(b) = y.checked_add_signed(dy) else {
                return;
            };
            if a + n.len > self.bounds.steps
                || b >= self.bounds.lanes
                || !(-4..=4).contains(&(n.octave + oct))
            {
                return;
            }
            n.cell = (a, b);
            n.octave += oct;
        }
        self.apply(events, duplicate);
    }
    pub fn fill(&mut self, (x, y): Cell, (a, b): Cell) {
        self.current.selected.clear();
        for lane in y.min(b)..=y.max(b) {
            for step in x.min(a)..=x.max(a) {
                self.current.pattern.write(lane, step, step + 1, Some(0));
                self.current.selected.push((step, lane));
            }
        }
    }
}

/// Factory patterns replace the notes, keeping tempo, gate and loop controls.
pub const PRESETS: [&str; 6] = [
    "Single note",
    "Ascending",
    "Up and down",
    "Ringing guitar",
    "Chord pulses",
    "Octave bounce",
];
pub fn preset(index: usize) -> Pattern {
    let mut p = Pattern::empty();
    for x in 0..16 {
        match index {
            1 => p.write(x % 4, x, x + 1, Some(0)),
            2 => p.write([0, 1, 2, 3, 2, 1][x % 6], x, x + 1, Some(0)),
            3 if x % 8 < 4 => p.write(x % 8, x, x + 8 - x % 8, Some(0)),
            4 if matches!(x % 8, 0 | 3 | 6) => {
                for y in 0..4 {
                    p.write(y, x, x + 2, Some(0));
                }
            }
            5 => p.write(x / 2 % 3, x, x + 1, Some((x % 2) as i8)),
            0 => return Pattern::default(),
            _ => {}
        }
    }
    p
}
