//! Bounded logical history with independent, non-destructive readers.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
pub const CAPACITY: usize = 1024;
pub const MAX_PAGE: u32 = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cursor {
    pub generation: u64,
    pub seq: u64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum Event {
    Physics(crate::physics::Record),
    PhysicsMove {
        entity: String,
        position_m: [f32; 3],
    },
    InputAction {
        action: String,
    },
    TimelineAction {
        action: String,
    },
    TriggerAction {
        action: String,
    },
    TimerAction {
        action: String,
    },
    SceneChange {
        scene: String,
    },
    Signal {
        signal: String,
    },
    PresentationCue {
        id: String,
    },
    Move {
        entity: String,
        xz: [f32; 2],
    },
    TerrainContact {
        entity: String,
    },
    Outcome {
        value: crate::actions::Outcome,
    },
}
#[derive(Debug, PartialEq, Serialize)]
pub struct Record {
    pub generation: u64,
    pub seq: u64,
    pub tick: u64,
    #[serde(flatten)]
    pub event: Event,
}
#[derive(Debug, PartialEq)]
pub struct History {
    generation: u64,
    next: u64,
    records: VecDeque<Record>,
}
impl Default for History {
    fn default() -> Self {
        Self {
            generation: 1,
            next: 0,
            records: VecDeque::new(),
        }
    }
}
impl History {
    pub fn cursor(&self) -> Cursor {
        Cursor {
            generation: self.generation,
            seq: self.next,
        }
    }
    pub fn push(&mut self, tick: u64, event: Event) {
        if self.records.len() == CAPACITY {
            self.records.pop_front();
        }
        self.records.push_back(Record {
            generation: self.generation,
            seq: self.next,
            tick,
            event,
        });
        self.next += 1;
    }
    /// An empty history whose cursors cannot be taken for those of `previous`.
    pub fn following(previous: &Self) -> Self {
        Self {
            generation: previous.generation + 1,
            ..Self::default()
        }
    }
    pub fn reset(&mut self) {
        self.generation += 1;
        self.next = 0;
        self.records.clear();
    }
    pub fn read(
        &self,
        cursor: Option<Cursor>,
        limit: u32,
    ) -> crate::scene::Result<serde_json::Value> {
        use serde_json::json;
        let earliest = Cursor {
            generation: self.generation,
            seq: self.next - self.records.len() as u64,
        };
        let previous = cursor.unwrap_or(Cursor {
            generation: self.generation,
            seq: 0,
        });
        let bad = |code, cause, reset| {
            let mut e = crate::scene::error(
                code,
                cause,
                "Read game.state for the current cursor; omit cursor to read retained history",
            );
            e["earliest"] = json!(earliest);
            e["reset"] = json!(reset);
            e
        };
        if !(1..=MAX_PAGE).contains(&limit) {
            return Err(bad("invalid_event_limit", "Use limit 1..128", false));
        }
        if previous.generation != self.generation {
            return Err(bad(
                "event_generation",
                "History was reset or cursor generation is invalid",
                true,
            ));
        }
        if previous.seq > self.next {
            return Err(bad("event_cursor", "Cursor is ahead of history", false));
        }
        let start = previous.seq.max(earliest.seq);
        let records: Vec<_> = self
            .records
            .iter()
            .skip((start - earliest.seq) as usize)
            .take(limit as usize)
            .collect();
        let next = Cursor {
            generation: self.generation,
            seq: start + records.len() as u64,
        };
        Ok(
            json!({"previous":previous,"next":next,"earliest":earliest,"dropped":earliest.seq.saturating_sub(previous.seq),"total_dropped":earliest.seq,"reset":false,"events":records}),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_readers_overflow_and_reset_are_explicit() {
        let mut log = History::default();
        let start = log.cursor();
        for tick in 0..(CAPACITY + 5) as u64 {
            log.push(
                tick,
                Event::InputAction {
                    action: "wait".into(),
                },
            );
        }
        let page = log.read(Some(start), 2).unwrap();
        assert_eq!(page["dropped"], 5);
        assert_eq!(page["events"][0]["seq"], 5);
        assert_eq!(page["next"]["seq"], 7);
        assert_eq!(log.read(Some(start), 2).unwrap(), page);
        let next: Cursor = serde_json::from_value(page["next"].clone()).unwrap();
        assert_eq!(log.read(Some(next), 1).unwrap()["events"][0]["seq"], 7);
        assert_eq!(
            log.read(None, 0).unwrap_err()["code"],
            "invalid_event_limit"
        );
        assert_eq!(
            log.read(
                Some(Cursor {
                    generation: 1,
                    seq: 99999
                }),
                1
            )
            .unwrap_err()["code"],
            "event_cursor"
        );
        log.reset();
        assert_eq!(
            log.read(Some(next), 1).unwrap_err()["code"],
            "event_generation"
        );
        assert_eq!(log.read(None, 1).unwrap()["events"], serde_json::json!([]));
    }
}
