//! `macworp-hub-validate`: checks the entries of a hub repository and writes its index.

use std::{path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};
use macworp_hub_validator::{HubDirectory, Problem, online};

/// Checks and indexes a MAcWorP workflow hub repository.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    /// What to do
    #[command(subcommand)]
    command: Command,
}

/// The commands.
#[derive(Subcommand)]
enum Command {
    /// Check every entry against the rules of the hub (what a pull request has to pass)
    Check {
        /// Hub directory with `entries/`
        directory: PathBuf,
        /// Also ask the repositories (`git ls-remote`): they must answer and the tags exist
        #[arg(long)]
        online: bool,
        /// Also require `index.json` to be up to date (after the index was generated)
        #[arg(long)]
        require_current_index: bool,
    },
    /// Check every entry, then (re)write `index.json`
    Index {
        /// Hub directory with `entries/`
        directory: PathBuf,
    },
}

/// Prints the problems (as annotations inside GitHub Actions) and gives the exit code.
///
/// # Arguments
/// * `problems` - what was found, empty for success
fn report(problems: &[Problem]) -> ExitCode {
    let annotate = std::env::var_os("GITHUB_ACTIONS").is_some();
    for problem in problems {
        if annotate {
            println!("{}", problem.annotation());
        } else {
            eprintln!("{problem}");
        }
    }
    if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("{} problem(s)", problems.len());
        ExitCode::FAILURE
    }
}

fn main() -> ExitCode {
    match Cli::parse().command {
        Command::Check {
            directory,
            online,
            require_current_index,
        } => {
            let hub = HubDirectory::new(directory);
            let entries = match hub.entries() {
                Ok(entries) => entries,
                Err(problems) => return report(&problems),
            };
            let mut problems = Vec::new();
            if online {
                for loaded in &entries {
                    if let Err(message) = online::check_source(&loaded.entry) {
                        problems.push(Problem::new(format!("entries/{}.json", loaded.id), message));
                    }
                }
            }
            if require_current_index && let Err(found) = hub.check_index_current(&entries) {
                problems.extend(found);
            }
            if problems.is_empty() {
                println!("{} entries ok", entries.len());
            }
            report(&problems)
        }
        Command::Index { directory } => {
            let hub = HubDirectory::new(directory);
            match hub.entries().and_then(|entries| {
                hub.write_index(&entries)?;
                Ok(entries.len())
            }) {
                Ok(count) => {
                    println!("index.json written, {count} entries");
                    ExitCode::SUCCESS
                }
                Err(problems) => report(&problems),
            }
        }
    }
}
