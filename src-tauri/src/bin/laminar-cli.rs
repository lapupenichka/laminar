use std::io::Write;
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let done = laminar_cli::run(std::env::args_os(), laminar_cli::World::of_user()).await;
    let _ = std::io::stdout().write_all(done.out.as_bytes());
    let _ = std::io::stderr().write_all(done.err.as_bytes());
    ExitCode::from(done.code)
}
