mod analyzer;
mod beacon;
mod cli;
mod command;
mod event;
mod report;

use std::env;
use std::io::{self, IsTerminal, Read};

use anyhow::Result;
use clap::{CommandFactory, Parser};

use crate::analyzer::CommandOutput;
use crate::cli::{Cli, Command};

fn main() -> Result<()> {
    if stdin_mode_requested() {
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
        let json_stream = env::args_os().any(|arg| arg == "--json-stream");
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
        if json_stream {
            command::emit_stdin_stream(&output, report)?;
        } else {
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        return Ok(());
    }

    let cli = Cli::parse();

    match cli.command {
        Command::Run(args) => {
            if args.json_stream {
                command::run_json_stream(args)?;
            } else {
                let report = command::run(args)?;
                println!("{}", serde_json::to_string_pretty(&report)?);
            }
        }
    }

    Ok(())
}

fn stdin_mode_requested() -> bool {
    let mut args = env::args_os();
    let _program = args.next();
    args.all(|arg| arg == "--json-stream")
}
