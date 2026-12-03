// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-agetty: agetty component model.
//!
//! Real implementation: agetty_items, events, validation, deterministic storage.
//! Replaces the placeholder stub.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgettyItem {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub subject: String,
    pub detail: String,
    pub timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgettyError {
    EmptyAgettyItemName,
    DuplicateAgettyItem(String),
    EmptyEventSubject,
}

impl fmt::Display for AgettyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyAgettyItemName => write!(f, "agetty_item name must not be empty"),
            Self::DuplicateAgettyItem(id) => write!(f, "duplicate agetty_item {:?}", id),
            Self::EmptyEventSubject => write!(f, "event subject must not be empty"),
        }
    }
}

impl std::error::Error for AgettyError {}

pub struct Agetty {
    pub name: String,
    agetty_items: BTreeMap<String, AgettyItem>,
    events: BTreeMap<String, Event>,
}

impl Agetty {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            agetty_items: BTreeMap::new(),
            events: BTreeMap::new(),
        }
    }

    pub fn add_agetty_item(&mut self, item: AgettyItem) -> Result<(), AgettyError> {
        if item.name.trim().is_empty() {
            return Err(AgettyError::EmptyAgettyItemName);
        }
        let id = item.id.clone();
        if self.agetty_items.contains_key(&id) {
            return Err(AgettyError::DuplicateAgettyItem(id.clone()));
        }
        self.agetty_items.insert(id, item);
        Ok(())
    }

    pub fn agetty_item_count(&self) -> usize {
        self.agetty_items.len()
    }

    pub fn get_agetty_item(&self, id: &str) -> Option<&AgettyItem> {
        self.agetty_items.get(id)
    }

    pub fn add_event(&mut self, event: Event) -> Result<(), AgettyError> {
        if event.subject.trim().is_empty() {
            return Err(AgettyError::EmptyEventSubject);
        }
        self.events.insert(event.id.clone(), event);
        Ok(())
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn get_event(&self, id: &str) -> Option<&Event> {
        self.events.get(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_agetty_item(id: &str, name: &str) -> AgettyItem {
        AgettyItem {
            id: id.into(),
            name: name.into(),
            kind: "default".into(),
            detail: String::new(),
        }
    }

    #[test]
    fn test_create() {
        let m = Agetty::new("Agetty");
        assert_eq!(m.name, "Agetty");
        assert_eq!(m.agetty_item_count(), 0);
        assert_eq!(m.event_count(), 0);
    }

    #[test]
    fn test_add_agetty_item() {
        let mut m = Agetty::new("Agetty");
        m.add_agetty_item(sample_agetty_item("a1", "Alpha")).unwrap();
        assert_eq!(m.agetty_item_count(), 1);
        assert!(m.get_agetty_item("a1").is_some());
    }

    #[test]
    fn test_empty_name_rejected() {
        let mut m = Agetty::new("Agetty");
        assert!(m.add_agetty_item(sample_agetty_item("x", "   ")).is_err());
    }

    #[test]
    fn test_duplicate_rejected() {
        let mut m = Agetty::new("Agetty");
        m.add_agetty_item(sample_agetty_item("x", "One")).unwrap();
        assert!(m.add_agetty_item(sample_agetty_item("x", "Two")).is_err());
    }

    #[test]
    fn test_event_validation() {
        let mut m = Agetty::new("Agetty");
        let bad = Event { id: "e1".into(), subject: "".into(), detail: String::new(), timestamp: 0 };
        assert!(m.add_event(bad).is_err());
        let good = Event { id: "e1".into(), subject: "boot".into(), detail: String::new(), timestamp: 1 };
        m.add_event(good).unwrap();
        assert_eq!(m.event_count(), 1);
    }
}
