use anyhow::{Result, bail};
use boo::{
    cli::{Cli, Cmd, TodoCmd},
    config::BooDirs,
    convert, ffmpeg, registry,
    todo::TodoStore,
    tui,
};
use clap::{CommandFactory, Parser};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;

fn ensure_dirs() -> Result<BooDirs> {
    let dirs = BooDirs::discover()?;
    dirs.ensure()?;
    Ok(dirs)
}

fn load_todo() -> Result<TodoStore> {
    let dirs = ensure_dirs()?;
    TodoStore::load(dirs.todo_json())
}

fn run_convert(
    input: PathBuf,
    to: Option<String>,
    preset: Option<String>,
    output: Option<PathBuf>,
    overwrite: bool,
    extra_args: Vec<String>,
) -> Result<()> {
    let prep = convert::prepare(input, to, preset, output, overwrite, extra_args)?;

    if let Ok(info) = convert::probe(&prep.input) {
        let video = info.video_codec.clone();
        let audio = info.audio_codec.clone();
        let mut parts: Vec<String> = Vec::new();
        if let Some(dur) = info.duration_sec {
            parts.push(format!("duration {dur:.1}s"));
        }

        match (video, info.width, info.height) {
            (Some(codec), Some(w), Some(h)) => parts.push(format!("video {codec} {w}x{h}")),
            (Some(codec), _, _) => parts.push(format!("video {codec}")),
            _ => {}
        }

        if let Some(codec) = audio {
            parts.push(format!("audio {codec}"));
        }

        if !parts.is_empty() {
            println!("Input: {}", parts.join(", "));
        }
    }

    println!(
        "Converting {} -> {} [{}]",
        prep.input.display(),
        prep.output.display(),
        prep.preset.name
    );

    let mut last: Option<u8> = None;
    convert::run(&prep, &mut |pct| {
        if last != Some(pct) {
            last = Some(pct);
            print!("{pct}%   ");
            let _ = std::io::stdout().flush();
        }
    })?;

    println!("\nDone: {}", prep.output.display());

    Ok(())
}

fn run_todo_cli(action: Option<TodoCmd>) -> Result<()> {
    match action {
        None => {
            ensure_dirs()?;
            tui::run(tui::index_of("Todo"))
        }
        Some(TodoCmd::Add { text }) => {
            let mut store = load_todo()?;
            match store.add(&text.join(" ")) {
                Some(item) => {
                    store.save()?;
                    println!("added #{}: {}", item.id, item.text);
                    Ok(())
                }
                None => bail!("todo text is empty"),
            }
        }
        Some(TodoCmd::List) => {
            let store = load_todo()?;
            if store.is_empty() {
                println!("No todos.");
            }

            for (index, item) in store.items().iter().enumerate() {
                let mark = if item.done { "x" } else { " " };
                println!("{}. [{mark}] {} ({})", index + 1, item.text, item.id);
            }

            Ok(())
        }
        Some(TodoCmd::Done { id }) => {
            let mut store = load_todo()?;
            if store.set_done(id, true) {
                store.save()?;
                println!("done #{id}");
                Ok(())
            } else {
                bail!("no todo with id: {}", id);
            }
        }
        Some(TodoCmd::Remove { id }) => {
            let mut store = load_todo()?;
            if store.remove(id) {
                store.save()?;
                println!("removed #{id}");
                Ok(())
            } else {
                bail!("no todo with id: {}", id);
            }
        }
        Some(TodoCmd::Clear) => {
            let mut store = load_todo()?;
            let count = store.clear();
            store.save()?;
            println!("cleared {count} todo(s)");
            Ok(())
        }
    }
}

fn list_tools() -> Result<()> {
    let dirs = BooDirs::discover()?;
    let tools = registry::load(&dirs.tools_toml())?;

    println!("Built-in tools:");
    for tool in tui::TOOLS {
        println!("  {:<12} {}", registry::builtin_slug(tool.title), tool.desc);
    }

    println!("\nCustom tools ({}):", dirs.tools_toml().display());
    if tools.is_empty() {
        println!("  No tools found");
    } else {
        for tool in &tools {
            let desc = if tool.desc.is_empty() {
                tool.cmd.join(" ")
            } else {
                tool.desc.clone()
            };

            println!("  {:<12} {}", tool.name, desc);
        }
    }

    Ok(())
}

fn run_registered_tool(name: &str, args: &[String]) -> Result<()> {
    let slug = name.to_lowercase();

    match slug.as_str() {
        "clock" => {
            ensure_dirs()?;
            tui::run(tui::index_of("Clock"))
        }
        "todo" => {
            ensure_dirs()?;
            tui::run(tui::index_of("Todo"))
        }
        _ => {
            if registry::BUILTIN_NAMES.contains(&slug.as_str()) {
                bail!("This tool is planned to be implemented some time in the future...");
            }

            let dirs = BooDirs::discover()?;
            let tools = registry::load(&dirs.tools_toml())?;
            match registry::find(&tools, &slug) {
                Some(tool) => registry::run_external(tool, args),
                None => bail!("unknown tool: {}", name),
            }
        }
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        None => {
            if std::io::stdout().is_terminal() {
                ensure_dirs()?;
                tui::run(None)
            } else {
                Cli::command().print_help()?;
                println!();
                Ok(())
            }
        }
        Some(Cmd::Doctor) => ffmpeg::doctor(),
        Some(Cmd::Clock) => {
            ensure_dirs()?;
            tui::run(tui::index_of("Clock"))
        }
        Some(Cmd::Todo { action }) => run_todo_cli(action),
        Some(Cmd::Convert {
            input,
            to,
            preset,
            output,
            overwrite,
            ffmpeg_args,
        }) => run_convert(input, to, preset, output, overwrite, ffmpeg_args),
        Some(Cmd::Run { list: true, .. }) => list_tools(),
        Some(Cmd::Run {
            list: false,
            tool: Some(name),
            args,
        }) => run_registered_tool(&name, &args),
        Some(Cmd::Run {
            list: false,
            tool: None,
            ..
        }) => {
            bail!("usage: boo run <tool> [-- args]");
        }
        _ => {
            bail!("Invalid tool.");
        }
    }
}
