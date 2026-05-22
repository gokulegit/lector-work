mod analyzer;
mod cli;
mod command;
mod report;

use std::env;
use std::io::{self, IsTerminal, Read};

use anyhow::Result;
use clap::{CommandFactory, Parser};

use crate::analyzer::CommandOutput;
use crate::cli::{Cli, Command};

fn main() -> Result<()> {
    if env::args_os().len() == 1 {
        if io::stdin().is_terminal() {
            Cli::command().print_help()?;
            println!();
            return Ok(());
        }

        let mut input_bytes = Vec::new();
        io::stdin().read_to_end(&mut input_bytes)?;
        let input = String::from_utf8_lossy(&input_bytes).to_string();
        if input.trim().is_empty() {
            Cli::command().print_help()?;
            println!();
            return Ok(());
        }

        let cwd_path = env::current_dir()?;
        let cwd = cwd_path.display().to_string();
        let output = CommandOutput {
            command: vec!["<stdin>".to_string()],
            cwd,
            cwd_path,
            exit_code: None,
            stdout: input,
            stderr: String::new(),
        };
        let analyzer = analyzer::select(None, &output.command);
        let report = analyzer.analyze(&output);
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let cli = Cli::parse();

    match cli.command {
        Command::Run(args) => {
            let report = command::run(args)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
    }

    Ok(())
}
