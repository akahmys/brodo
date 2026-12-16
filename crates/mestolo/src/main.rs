//! The `mestolo` program: runs the command its arguments give, and on an error writes it to
//! standard error and exits with status 2 for a command line refused, 1 otherwise. Standard
//! output closed by its reader, as by `head`, ends the program quietly with status 0, but
//! where a file is written to it, by `-o -`, which is then cut short. Standard error closed
//! loses the error's message, not its status.

use std::io::Write;
use std::process::ExitCode;

use mestolo::args::Command;

mod watched;

use watched::Watched;

fn main() -> ExitCode {
    let mut out = Watched { inner: std::io::stdout().lock(), closed: false };
    let parsed = mestolo::args::parse(std::env::args_os().skip(1));
    let file_out = parsed.as_ref().is_ok_and(writes_file_out);
    let done = parsed
        .and_then(|c| mestolo::run(&c, &mut out, &mut std::io::stderr().lock()))
        .and_then(|()| Ok(out.flush()?));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) if out.closed && !file_out => ExitCode::SUCCESS,
        // Standard error closed by its reader loses the message, not the status.
        Err(e) if e.is_usage() => {
            writeln!(std::io::stderr(), "mestolo: {e}\n\n{}", mestolo::USAGE).ok();
            ExitCode::from(2)
        }
        Err(e) => {
            writeln!(std::io::stderr(), "mestolo: {e}").ok();
            ExitCode::FAILURE
        }
    }
}

/// Whether `command` writes its file to standard output, by `-o -`.
fn writes_file_out(command: &Command) -> bool {
    match command {
        Command::Slice(s) => s.output.is_standard(),
        Command::Convert(c) => c.output.is_standard(),
        Command::Help | Command::HelpOn(_) | Command::Version | Command::Info(_) | _ => false,
    }
}
