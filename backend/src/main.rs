use ai_tavern::agent::Agent;
use ai_tavern::args::Cli;
use ai_tavern::cli;
use ai_tavern::server::start_server;
use clap::Parser;
use std::error::Error;

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let args = Cli::parse();
    let agent = Agent::new(&args)?;
    let server = start_server(agent).await?;

    println!("Ollama agent ready: model={}", args.ollama_model);

    if args.serve_only {
        println!("Running in server-only mode. Press Ctrl-C to stop.");
        tokio::signal::ctrl_c().await?;
        server.shutdown().await?;
        return Ok(());
    }

    println!("Type your prompt and press Enter (type 'exit' or 'quit' to quit):\n");

    let cli_result = cli::run(server.addr()).await;
    let shutdown_result = server.shutdown().await;

    cli_result?;
    shutdown_result?;

    Ok(())
}
