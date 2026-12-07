//! Noninteractive command-line entry point for the local knowledge workspace.

mod cli;

fn main() -> std::process::ExitCode {
    cli::run()
}
