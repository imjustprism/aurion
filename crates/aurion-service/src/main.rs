//! Aurion's lighting service as a program: runs [`aurion_service::run`] and says why it could
//! not start.

use std::process::ExitCode;

fn main() -> ExitCode {
    match aurion_service::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            aurion_service::report(&error);
            ExitCode::FAILURE
        }
    }
}
