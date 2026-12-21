mod agent;
mod args;

use agent::Agent;
use args::Cli;
use clap::Parser;
use std::io::{self, Write};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let mut agent = Agent::new(&cli)?;

    println!("Ollama agent ready: model={}", cli.ollama_model);
    println!("Type your prompt and press Enter (type 'exit' or 'quit' to quit):\n");

    let stdin = io::stdin();
    let mut line = String::new();

    loop {
        print!("> ");
        io::stdout().flush()?;

        line.clear();
        if stdin.read_line(&mut line)? == 0 {
            break;
        }

        let prompt = line.trim();
        if prompt.is_empty() {
            continue;
        }
        if matches!(prompt, "exit" | "quit") {
            break;
        }

        match agent.ask(prompt).await {
            Ok(reply) => println!("{reply}\n"),
            Err(err) => {
                eprintln!("error: {err}");
                let mut source = err.source();
                while let Some(cause) = source {
                    eprintln!("  caused by: {cause}");
                    source = cause.source();
                }
                eprintln!();
            }
        }
    }

    Ok(())
}
