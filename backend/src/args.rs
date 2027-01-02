use clap::Parser;

/// Local Ollama CLI agent
#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Cli {
    /// Base URL for the Ollama server
    #[arg(long, env = "OLLAMA_BASE_URL", value_parser = parse_non_empty)]
    pub ollama_base_url: String,

    /// Model name to send requests to
    #[arg(long, env = "OLLAMA_MODEL", value_parser = parse_non_empty)]
    pub ollama_model: String,

    /// Run only the HTTP server without starting the interactive CLI loop
    #[arg(long, default_value_t = false)]
    pub serve_only: bool,
}

fn parse_non_empty(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Err("value cannot be empty or whitespace".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}
