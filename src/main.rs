use ai_tavern::agent::Agent;
use ai_tavern::args::Cli;
use ai_tavern::server::start_server;
use clap::Parser;
use std::error::Error;
use std::io::{self, Write};

fn print_error_chain(err: &(dyn Error + 'static)) {
    eprintln!("error: {err}");
    let mut source = err.source();
    while let Some(cause) = source {
        eprintln!("  caused by: {cause}");
        source = cause.source();
    }
    eprintln!();
}

async fn ask_and_print(agent: &mut Agent, prompt: &str) -> Result<(), Box<dyn Error>> {
    let mut stdout = io::stdout();
    agent
        .ask(prompt, |token| {
            write!(stdout, "{token}")?;
            stdout.flush()
        })
        .await?;
    writeln!(stdout)?;
    writeln!(stdout)?;
    Ok(())
}

async fn run_cli(agent: &mut Agent) -> Result<(), Box<dyn Error>> {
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

        if let Err(err) = ask_and_print(agent, prompt).await {
            println!();
            print_error_chain(err.as_ref());
        }
    }

    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();
    let mut agent = Agent::new(&cli)?;
    let server = start_server().await?;

    println!("Ollama agent ready: model={}", cli.ollama_model);
    println!("Type your prompt and press Enter (type 'exit' or 'quit' to quit):\n");

    let cli_result = run_cli(&mut agent).await;
    let shutdown_result = server.shutdown().await;

    cli_result?;
    shutdown_result?;

    Ok(())
}
