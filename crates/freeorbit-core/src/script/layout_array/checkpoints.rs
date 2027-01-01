//! Host-owned, immutable (offset, state) pairs. Batches stage a cheap clone
//! and publish it only after their final document/cancellation fence.
use super::*;
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone)]
pub(super) struct CarriedState {
    value: Arc<ScriptValue>,
    bytes: usize,
}
impl CarriedState {
    pub fn new(value: ScriptValue) -> Result<Self, String> {
        let bytes = Self::validate(&value)?;
        Ok(Self {
            value: Arc::new(value),
            bytes,
        })
    }
    pub fn validate(value: &ScriptValue) -> Result<usize, String> {
        value.validate()?;
        let bytes = value.retained_bytes();
        if bytes > MAX_LAYOUT_ARRAY_STATE_BYTES {
            return Err("layout array state exceeds 8 KiB".into());
        }
        Ok(bytes)
    }
    pub fn value(&self) -> &ScriptValue {
        &self.value
    }
}

#[derive(Clone)]
pub(super) struct Boundary {
    pub offset: u64,
    pub state: Option<CarriedState>,
}
impl Boundary {
    fn state_bytes(&self) -> usize {
        self.state.as_ref().map_or(0, |state| state.bytes)
    }
}

#[derive(Clone)]
pub(super) struct Checkpoints {
    entries: BTreeMap<u64, Boundary>,
    bytes: usize,
}
impl Checkpoints {
    pub fn new(origin: Boundary) -> Self {
        Self {
            bytes: origin.state_bytes(),
            entries: BTreeMap::from([(0, origin)]),
        }
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn offset(&self, index: u64) -> Option<u64> {
        self.entries.get(&index).map(|boundary| boundary.offset)
    }
    pub fn nearest(&self, index: u64) -> (u64, Boundary) {
        let (&index, boundary) = self
            .entries
            .range(..=index)
            .next_back()
            .expect("origin retained");
        (index, boundary.clone())
    }
    pub fn insert(&mut self, index: u64, boundary: Boundary) {
        self.bytes += boundary.state_bytes();
        if let Some(old) = self.entries.insert(index, boundary) {
            self.bytes -= old.state_bytes();
        }
    }
    pub fn trim(&mut self, end: u64, resume: u64) {
        while self.entries.len() > MAX_LAYOUT_ARRAY_CHECKPOINTS
            || self.bytes > MAX_LAYOUT_ARRAY_CHECKPOINT_STATE_BYTES
        {
            // At most three pinned states fit in the aggregate budget.
            let evict = self
                .entries
                .keys()
                .copied()
                .find(|key| *key != 0 && *key != end && *key != resume)
                .expect("unpinned checkpoint exists");
            self.bytes -= self
                .entries
                .remove(&evict)
                .expect("selected checkpoint")
                .state_bytes();
        }
    }
}
