use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    agent_round_table::cli::run(std::env::args().skip(1).collect()).await
}
