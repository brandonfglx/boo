use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const BUILTIN_NAMES: &[&str] = &[
    "convert",
    "script",
    "soundbox",
    "visualizer",
    "toascii",
    "crush",
    "clock",
    "todo",
    "player",
];

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ToolsFile {
    #[serde(default)]
    pub tools: Vec<ExternalTool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExternalTool {
    pub name: String,
    #[serde(default)]
    pub desc: String,
    pub cmd: Vec<String>,
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    #[serde(default)]
    pub env: HashMap<String, String>,
}

pub fn builtin_slug(title: &str) -> String {
    title.to_lowercase()
}

pub fn load(path: &Path) -> Result<Vec<ExternalTool>> {
    if !path.exists() {
        return Ok(Vec::new());
    }

    let raw =
        fs::read_to_string(path).with_context(|| format!("could not read: {}", path.display()))?;
    parse(&raw).with_context(|| format!("invalid tools file: {}", path.display()))
}

fn parse(raw: &str) -> Result<Vec<ExternalTool>> {
    let file: ToolsFile = toml::from_str(raw).context("toml parse error")?;
    let mut seen: Vec<String> = Vec::new();

    for tool in &file.tools {
        if tool.name.trim().is_empty() {
            bail!("tool has an empty name");
        }

        if tool.cmd.is_empty() || tool.cmd[0].trim().is_empty() {
            bail!("{} has no associated command", tool.name);
        }

        if BUILTIN_NAMES.contains(&tool.name.to_lowercase().as_str()) {
            bail!("{} has the same name as a built-in tool", tool.name);
        }

        if seen.contains(&tool.name) {
            bail!("duplicate tool name: {}", tool.name);
        }

        seen.push(tool.name.clone());
    }

    Ok(file.tools)
}

pub fn find<'a>(tools: &'a [ExternalTool], name: &str) -> Option<&'a ExternalTool> {
    tools.iter().find(|t| t.name.eq_ignore_ascii_case(name))
}

pub fn run_external(tool: &ExternalTool, args: &[String]) -> Result<()> {
    let Some((prog, rest)) = tool.cmd.split_first() else {
        bail!("{} has an empty command", tool.name);
    };

    let mut cmd = Command::new(prog);
    cmd.args(rest).args(args);

    if let Some(cwd) = &tool.cwd {
        cmd.current_dir(cwd);
    }

    for (k, v) in &tool.env {
        cmd.env(k, v);
    }

    cmd.env("BOO_TOOL_NAME", &tool.name);

    let status = cmd
        .status()
        .with_context(|| format!("failed to run: {}", tool.name))?;
    if status.success() {
        Ok(())
    } else {
        bail!("{} exited with {}", tool.name, status);
    }
}
