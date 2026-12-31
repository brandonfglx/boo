use anyhow::{Context, Result};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct BooDirs {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl BooDirs {
    pub fn discover() -> Result<Self> {
        let project = directories::ProjectDirs::from("net", "froglux", "boo")
            .context("cannot create config directory")?;
        Ok(Self {
            config: project.config_dir().to_path_buf(),
            data: project.data_dir().to_path_buf(),
        })
    }

    pub fn ensure(&self) -> Result<()> {
        std::fs::create_dir_all(&self.config)
            .with_context(|| format!("failed to create config dir {}", self.config.display()))?;
        std::fs::create_dir_all(&self.data)
            .with_context(|| format!("failed to create data dir {}", self.config.display()))?;
        Ok(())
    }

    pub fn tools_toml(&self) -> PathBuf {
        self.config.join("tools.toml")
    }

    pub fn settings_toml(&self) -> PathBuf {
        self.config.join("settings.toml")
    }

    pub fn todo_json(&self) -> PathBuf {
        self.data.join("todo.json")
    }

    pub fn log_file(&self) -> PathBuf {
        self.data.join("boo.log")
    }
}
