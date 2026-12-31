use crate::config::BooDirs;
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct FoundTool {
    pub name: &'static str,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

pub fn locate(name: &str) -> Option<PathBuf> {
    let exe_name = if std::env::consts::EXE_EXTENSION.is_empty() {
        name.to_owned()
    } else {
        format!("{name}.{}", std::env::consts::EXE_EXTENSION)
    };

    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(&exe_name))
        .find(|path| path.is_file())
}

pub fn version_line(path: &Path) -> Option<String> {
    let out = Command::new(path).arg("-version").output().ok()?;
    if !out.status.success() {
        return None;
    }

    String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .map(|str| str.trim().to_owned())
}

pub fn doctor() -> Result<()> {
    let dirs = BooDirs::discover()?;
    dirs.ensure()?;

    println!("boo data:");
    println!("  config dir: {}", dirs.config.display());
    println!("  data dir: {}", dirs.data.display());
    println!(
        "  tools.toml: {}",
        if dirs.tools_toml().exists() {
            "present"
        } else {
            "not found"
        }
    );

    let mut missing: Vec<&str> = Vec::new();
    for name in ["ffmpeg", "ffprobe"] {
        match locate(name) {
            Some(path) => {
                let version = version_line(&path).unwrap_or_else(|| "unknown version".into());
                println!("  {name}: OK {} ({version})", path.display());
            }
            None => {
                println!("  {name}: NOT FOUND");
                missing.push(name);
            }
        }
    }

    if missing.is_empty() {
        println!("\nAll checks passed.");
        Ok(())
    } else {
        bail!("\nMissing ffmpeg!");
    }
}
