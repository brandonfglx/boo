use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "boo", version, about = "A One-Stop Shop for Developers", long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Simple file conversions using ffmpeg
    Convert {
        input: PathBuf,
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        preset: Option<String>,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
        #[arg(last = true, trailing_var_arg = true, allow_hyphen_values = true)]
        ffmpeg_args: Vec<String>,
    },
    /// Built-in text editor with a terminal on the side
    Script { file: Option<PathBuf> },
    /// Run scripts (or anything really...)
    Run {
        #[arg(long)]
        list: bool,
        tool: Option<String>,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Play any sound or video file rendered inside the TUI
    Play { file: PathBuf },
    /// Convert any photo or video into ASCII art
    Ascii { input: PathBuf },
    /// Create a waveform video from any .wav file
    Visualizer { input: PathBuf },
    /// Sound manipulator geared to bit crushing
    Crush { input: PathBuf },
    /// Create sounds using the keyboard
    Soundbox,
    /// An animated clock app
    Clock,
    /// A plain todo app
    Todo {
        #[command(subcommand)]
        action: Option<TodoCmd>,
    },
    /// Automated self inspections
    Doctor,
}

#[derive(Debug, Subcommand)]
pub enum TodoCmd {
    /// Add a todo item
    Add { text: Vec<String> },
    /// List todo items
    List,
    /// Mark a todo item as done
    Done { id: u64 },
    /// Delete a todo item by id
    Remove { id: u64 },
    /// Delete all todo items
    Clear,
}
