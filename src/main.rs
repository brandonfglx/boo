use anyhow::{Result, bail};
use boo::{
    cli::{Cli, Cmd},
    config::BooDirs,
    ffmpeg, tui,
};
use clap::{CommandFactory, Parser};
use std::io::IsTerminal;

fn ensure_dirs() -> Result<BooDirs> {
    let dirs = BooDirs::discover()?;
    dirs.ensure()?;
    Ok(dirs)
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
        Some(Cmd::Todo) => {
            ensure_dirs()?;
            tui::run(tui::index_of("Todo"))
        }
        Some(Cmd::Run { list: true, .. }) => {
            let _dirs = BooDirs::discover()?;

            println!("Built-in tools:");
            for tool in tui::TOOLS {
                println!("  {:<20} {}", tool.title, tool.desc);
            }

            Ok(())
        }
        Some(Cmd::Run {
            list: false,
            tool: Some(name),
            ..
        }) => {
            bail!("whoops! not done");
        }
        _ => {
            bail!("whoops! not done");
        }
    }
}
