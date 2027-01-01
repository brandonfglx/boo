use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TodoItem {
    pub id: u64,
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct TodoFile {
    #[serde(default)]
    items: Vec<TodoItem>,
    #[serde(default)]
    next_id: u64,
}

#[derive(Debug, Clone)]
pub struct TodoStore {
    path: PathBuf,
    items: Vec<TodoItem>,
    next_id: u64,
}

impl TodoStore {
    pub fn load(path: PathBuf) -> Result<Self> {
        if !path.exists() {
            return Ok(Self {
                path,
                items: Vec::new(),
                next_id: 1,
            });
        }

        let raw = fs::read_to_string(&path)
            .with_context(|| format!("could not read: {}", path.display()))?;
        if raw.trim().is_empty() {
            return Ok(Self {
                path,
                items: Vec::new(),
                next_id: 1,
            });
        }

        let file: TodoFile = serde_json::from_str(&raw)
            .with_context(|| format!("could not parse todo file: {}", path.display()))?;
        let max_id = file.items.iter().map(|i| i.id).max().unwrap_or(0);

        Ok(Self {
            path,
            items: file.items,
            next_id: file.next_id.max(max_id + 1).max(1),
        })
    }

    pub fn items(&self) -> &[TodoItem] {
        &self.items
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create: {}", parent.display()))?;
        }

        let file = TodoFile {
            items: self.items.clone(),
            next_id: self.next_id,
        };

        let json = serde_json::to_string_pretty(&file).context("could not serialize todos")?;
        let file_name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "todo json".to_string());
        let tmp = self.path.with_file_name(format!("{}.tmp", file_name));

        fs::write(&tmp, &json).with_context(|| format!("could not write: {}", tmp.display()))?;
        fs::rename(&tmp, &self.path)
            .with_context(|| format!("could not save: {}", self.path.display()))?;

        Ok(())
    }

    pub fn add(&mut self, text: &str) -> Option<TodoItem> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }

        let item = TodoItem {
            id: self.next_id,
            text: text.to_string(),
            done: false,
        };

        self.next_id += 1;
        self.items.push(item.clone());

        Some(item)
    }

    pub fn toggle(&mut self, id: u64) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.done = !item.done;
            true
        } else {
            false
        }
    }

    pub fn set_done(&mut self, id: u64, done: bool) -> bool {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.done = done;
            true
        } else {
            false
        }
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.items.len();
        self.items.retain(|i| i.id != id);
        self.items.len() < before
    }

    pub fn clear(&mut self) -> usize {
        let count = self.items.len();
        self.items.len();
        count
    }
}
