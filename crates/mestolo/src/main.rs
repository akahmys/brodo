//! The `mestolo` program: runs the command its arguments give, and on an error writes it to
//! standard error and exits with status 2 for a command line refused, 1 otherwise. Standard
//! output closed by its reader, as by `head`, ends the program quietly with status 0.

#![expect(clippy::print_stderr, reason = "a program reports its error on standard error")]

use std::io::Write;
use std::process::ExitCode;

mod watched;

use watched::Watched;

fn main() -> ExitCode {
    let mut out = Watched { inner: std::io::stdout().lock(), closed: false };
    let done = mestolo::args::parse(std::env::args_os().skip(1))
        .and_then(|c| mestolo::run(&c, &mut out))
        .and_then(|()| Ok(out.flush()?));
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) if out.closed => ExitCode::SUCCESS,
        Err(e) if e.is_usage() => {
            eprintln!("mestolo: {e}\n\n{}", mestolo::USAGE);
            ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("mestolo: {e}");
            ExitCode::FAILURE
        }
    }
}
