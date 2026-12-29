#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, hash::Hash};
use uuid::Uuid;

#[cfg(not(target_arch = "wasm32"))]
pub mod store;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Command<T, Time> {
    pub id: Uuid,
    pub change: T,
    pub due: Time,
    pub error: Option<String>,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub predecessor: Option<Uuid>,
    #[serde(default)]
    pub base: Option<u32>,
    /// Recorded by a client without revisions or receipts. The server matches
    /// it by key alone, as that client expected.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unversioned: bool,
}

pub trait Mutation {
    type Key: Eq + Hash;
    fn key(&self) -> Self::Key;
    fn base(&self) -> Option<u32>;
}

impl<T: Mutation, Time> Command<T, Time> {
    pub fn enqueue(queue: &mut Vec<Self>, change: T, due: Time) -> Uuid {
        let previous = queue.iter().rev().find(|p| p.change.key() == change.key());
        let base = match previous {
            Some(p) => p.base.and_then(|n| n.checked_add(1)),
            None => change.base(),
        };
        let id = Uuid::new_v4();
        queue.push(Self {
            id,
            predecessor: previous.map(|p| p.id),
            base,
            change,
            due,
            error: None,
            attempts: 0,
            unversioned: false,
        });
        id
    }

    /// Keep failed and ineligible heads in the ordering, even when skipping
    /// them to find work for an independent key.
    pub fn replayable(queue: &[Self]) -> impl Iterator<Item = &Self> {
        let mut seen = HashSet::new();
        queue
            .iter()
            .filter(move |p| seen.insert(p.change.key()) && p.error.is_none())
    }

    pub fn ready(queue: &[Self], now: Time, eligible: impl Fn(&T) -> bool) -> Option<&Self>
    where
        Time: Ord,
    {
        Self::replayable(queue).find(|p| p.due <= now && eligible(&p.change))
    }

    pub fn acknowledge(queue: &mut Vec<Self>, id: Uuid) -> Option<Self> {
        let index = queue.iter().position(|p| p.id == id)?;
        let key = queue[index].change.key();
        if queue[index].error.is_some() || queue[..index].iter().any(|p| p.change.key() == key) {
            return None;
        }
        Some(queue.remove(index))
    }

    pub fn backoff_ms(&mut self, entropy: u32) -> i64 {
        let ceiling = (2000_u32 << self.attempts.min(8)).min(300_000);
        self.attempts = self.attempts.saturating_add(1);
        i64::from(ceiling / 2 + entropy % (ceiling / 2 + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    impl Mutation for u8 {
        type Key = u8;
        fn key(&self) -> u8 {
            *self
        }
        fn base(&self) -> Option<u32> {
            Some(0)
        }
    }

    #[test]
    fn failed_head_blocks_only_its_key_and_ignores_late_receipts() {
        let mut queue = Vec::new();
        let failed = Command::enqueue(&mut queue, 1u8, 0);
        let later = Command::enqueue(&mut queue, 1u8, 0);
        let other = Command::enqueue(&mut queue, 2u8, 5);
        queue[0].error = Some("Conflict".into());
        assert!(Command::acknowledge(&mut queue, failed).is_none());
        assert!(Command::acknowledge(&mut queue, later).is_none());
        assert!(Command::ready(&queue, 0, |_| true).is_none());
        assert_eq!(
            Command::replayable(&queue)
                .map(|p| p.id)
                .collect::<Vec<_>>(),
            [other]
        );
        assert_eq!(Command::ready(&queue, 5, |_| true).unwrap().id, other);
    }

    #[test]
    fn backoff_jitters_and_caps_even_after_counter_saturation() {
        let mut queue = Vec::new();
        Command::enqueue(&mut queue, 1u8, 0);
        let op = &mut queue[0];
        for ceiling in [
            2000, 4000, 8000, 16000, 32000, 64000, 128000, 256000, 300000, 300000,
        ] {
            let mut other = op.clone();
            assert_eq!(op.backoff_ms(0), ceiling / 2);
            assert_eq!(other.backoff_ms((ceiling / 2) as u32), ceiling);
        }
        op.attempts = u32::MAX;
        assert!((150000..=300000).contains(&op.backoff_ms(u32::MAX)));
    }

    #[test]
    fn enqueue_send_ack_matches_fifo_under_reordered_and_duplicate_acks() {
        for trace in 0..256_u32 {
            let mut queue = Vec::new();
            let mut resolved = HashSet::new();
            let ids: Vec<_> = (0..4)
                .map(|i| Command::enqueue(&mut queue, i / 2, 0))
                .collect();
            for step in 0..4 {
                let index = ((trace >> (step * 2)) & 3) as usize;
                let id = ids[index];
                let expected = !resolved.contains(&id)
                    && (index.is_multiple_of(2) || resolved.contains(&ids[index - 1]));
                assert_eq!(Command::acknowledge(&mut queue, id).is_some(), expected);
                if expected {
                    assert!(resolved.insert(id));
                }
                assert_eq!(resolved.len() + queue.len(), 4);
                assert!(queue.iter().all(|p| !resolved.contains(&p.id)));
            }
            while let Some(head) = Command::ready(&queue, 0, |_| true) {
                let id = head.id;
                assert!(Command::acknowledge(&mut queue, id).is_some());
                assert!(resolved.insert(id));
            }
            assert_eq!(resolved.len(), 4);
        }
    }
}
