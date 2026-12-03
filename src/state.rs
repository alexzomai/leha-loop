//! Locked, atomic `{"<name>": {key: value}}` files: the branch runtime cache (state.json)
//! and the feature registry (features.json). Not the task registry.
use crate::util::*;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

fn lock_path(path: &Path) -> PathBuf {
    PathBuf::from(format!("{}.lock", path.display()))
}
pub fn load(path: &Path) -> Res<Map<String, Value>> {
    if !path.exists() {
        return Ok(Map::new());
    }
    match serde_json::from_str(&std::fs::read_to_string(path)?) {
        Ok(Value::Object(m)) => Ok(m),
        _ => Err(fail(format!("{} is not valid state; refusing to overwrite it", path.display()))),
    }
}
fn update(path: &Path, change: impl FnOnce(&mut Map<String, Value>)) -> Res<()> {
    let _guard = lock(&lock_path(path))?;
    let mut data = load(path)?;
    change(&mut data);
    atomic_json(path, &Value::Object(data))
}
pub fn init(path: &Path) -> Res<()> {
    if path.exists() {
        return Ok(());
    }
    update(path, |_| {})
}
/// One field, or "" when the entry or the field is missing.
pub fn get(path: &Path, name: &str, key: &str) -> String {
    load(path).ok().and_then(|d| d.get(name).map(|e| text(e, key))).unwrap_or_default()
}
pub fn set(path: &Path, name: &str, pairs: &[(&str, &str)]) -> Res<()> {
    update(path, |data| {
        let entry = data.entry(name.to_string()).or_insert_with(|| json!({}));
        for (k, v) in pairs {
            entry[*k] = json!(v);
        }
        entry["updated"] = json!(now());
    })
}
pub fn del(path: &Path, name: &str) -> Res<()> {
    update(path, |data| {
        data.remove(name);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_updates_do_not_lose_other_entries() {
        let dir = std::env::temp_dir().join(format!("lexa-state-{}", hex(6)));
        let path = dir.join("state.json");
        let handles: Vec<_> = (0..16)
            .map(|n| {
                let path = path.clone();
                std::thread::spawn(move || set(&path, &format!("b{n}"), &[("phase", "working")]).unwrap())
            })
            .collect();
        handles.into_iter().for_each(|h| h.join().unwrap());
        assert_eq!(load(&path).unwrap().len(), 16);
        assert_eq!(get(&path, "b3", "phase"), "working");
        assert_eq!(get(&path, "missing", "phase"), "");
        del(&path, "b3").unwrap();
        assert_eq!(load(&path).unwrap().len(), 15);
        std::fs::write(&path, "[]").unwrap();
        assert!(set(&path, "x", &[("a", "b")]).is_err(), "invalid state must not be overwritten");
        let _ = std::fs::remove_dir_all(dir);
    }
}
