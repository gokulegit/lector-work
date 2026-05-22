use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "lector")]
#[command(about = concat!(
    "Run commands and return compact deterministic diagnostics (build: ",
    env!("LECTOR_BUILD_PROFILE"),
    ")"
))]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Run(RunArgs),
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(long)]
    pub json_stream: bool,

    #[arg(long, default_value = ".")]
    pub cwd: PathBuf,

    #[arg(long)]
    pub analyzer: Option<String>,

    #[arg(last = true, required = true)]
    pub command: Vec<String>,
}
