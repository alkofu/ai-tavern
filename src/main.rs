mod agent;
mod args;

use args::Cli;
use clap::Parser;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let reply = agent::say_hi(&cli).await?;
    println!("{reply}");
    Ok(())
}
