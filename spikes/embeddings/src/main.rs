mod args;
mod bench;
mod check;
mod embedder;
mod machine;
mod model;
mod placement;
mod repo;
mod search;

use clap::Parser;

use args::{Args, Command};

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let report = match &args.command {
        Command::Chunks { repo } => repo::describe(&args.model, repo)?,
        Command::Bench(options) => bench::run(&args.model, options)?,
        Command::Check { repo, sample } => check::run(&args.model, repo, *sample)?,
        Command::Index { repo, batch } => search::index_and_search(&args.model, repo, *batch)?,
        Command::Placement => placement::run(&args.model)?,
    };
    let report = serde_json::to_string_pretty(&report)?;
    match &args.report {
        Some(file) => std::fs::write(file, report)?,
        None => println!("{report}"),
    }
    Ok(())
}
