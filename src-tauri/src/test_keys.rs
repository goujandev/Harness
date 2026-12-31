//! Ephemeral credentials for a separate, test-only desktop build.
use std::{collections::BTreeMap, sync::Mutex};

static VALUES: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub fn get(name: &str) -> Option<String> { VALUES.lock().unwrap().get(name).cloned() }
pub fn set(name: &str, value: &str) -> Result<(), String> {
    VALUES.lock().unwrap().insert(name.into(), value.into());
    Ok(())
}
pub fn delete(name: &str) { VALUES.lock().unwrap().remove(name); }
