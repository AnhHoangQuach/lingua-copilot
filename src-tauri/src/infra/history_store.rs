//! Past calls as one JSON file each, in the app's data folder.

use crate::app::ports::HistoryStore;
use crate::domain::history::{CallListItem, CallRecord};
use std::{fs, path::PathBuf};

pub struct HistoryFiles {
    dir: PathBuf,
}

impl HistoryFiles {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        // Ids are ours ("call-<ms>"); refuse anything that could leave the folder.
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("Mã cuộc gọi không hợp lệ.".into());
        }
        Ok(self.dir.join(format!("{id}.json")))
    }
}

impl HistoryStore for HistoryFiles {
    fn save(&self, record: &CallRecord) -> Result<(), String> {
        fs::create_dir_all(&self.dir).map_err(|e| e.to_string())?;
        let text = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
        fs::write(self.path(&record.id)?, text).map_err(|e| format!("Không lưu được lịch sử: {e}"))
    }

    fn list(&self) -> Vec<CallListItem> {
        let Ok(entries) = fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut items: Vec<CallListItem> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| fs::read_to_string(e.path()).ok())
            .filter_map(|t| serde_json::from_str::<CallRecord>(&t).ok())
            .map(|r| r.list_item())
            .collect();
        items.sort_by_key(|i| std::cmp::Reverse(i.started_at));
        items
    }

    fn load(&self, id: &str) -> Result<CallRecord, String> {
        let text = fs::read_to_string(self.path(id)?)
            .map_err(|_| "Không tìm thấy cuộc gọi này.".to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("File lịch sử bị hỏng: {e}"))
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        fs::remove_file(self.path(id)?).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::conversation::Conversation;

    #[test]
    fn saves_lists_loads_and_deletes() {
        let dir = std::env::temp_dir().join(format!("lingua-history-{}", std::process::id()));
        let store = HistoryFiles::new(dir.clone());
        assert!(store.list().is_empty());
        let turn = Conversation::sample_turn("Hello", "en");
        store
            .save(&CallRecord::new(1, 2, "", std::slice::from_ref(&turn)))
            .unwrap();
        store.save(&CallRecord::new(5, 6, "Nhật", &[turn])).unwrap();
        let list = store.list();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "Nhật", "newest first");
        assert_eq!(store.load("call-1").unwrap().turns[0].text, "Hello");
        assert!(store.load("../etc/passwd").is_err());
        store.delete("call-1").unwrap();
        assert_eq!(store.list().len(), 1);
        let _ = fs::remove_dir_all(dir);
    }
}
