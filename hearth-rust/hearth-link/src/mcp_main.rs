//! `hearth-mcp [--project PATH] [--files]`: Hearth Engine for any AI app, over the Model Context Protocol on its
//! standard input and output. Add it to the app's MCP servers, for example:
//!
//!     { "mcpServers": { "hearth-engine": { "command": "hearth-mcp", "args": ["--project", "/home/me/O3DE/Projects/NoclipProtocol"] } } }

use std::path::PathBuf;
use std::process::ExitCode;

use hearth_link::mcp::{serve, Local};
use hearth_link::{project_from, Transport};

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut project: Option<PathBuf> = None;
    let mut transport = Transport::Auto;
    while let Some(first) = args.first().cloned() {
        match first.as_str() {
            "--project" if args.len() > 1 => {
                project = Some(PathBuf::from(&args[1]));
                args.drain(..2);
            }
            "--files" => {
                transport = Transport::Files;
                args.remove(0);
            }
            "-h" | "--help" => {
                // Help goes to the error stream: the output is only for the protocol.
                eprintln!("hearth-mcp [--project PATH] [--files]: Hearth Engine over MCP on stdin/stdout");
                return ExitCode::SUCCESS;
            }
            other => {
                eprintln!("hearth-mcp: \"{other}\" isn't something it knows (--project PATH, --files)");
                return ExitCode::from(2);
            }
        }
    }
    let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let Some(project) = project_from(project.as_deref(), &here) else {
        eprintln!("hearth-mcp: which game? Give --project PATH (or set HEARTH_PROJECT, or start it in the game's folder).");
        return ExitCode::from(2);
    };
    eprintln!("hearth-mcp: serving {}", project.display());
    let backend = Local::new(&project, transport);
    match serve(&backend, std::io::stdin().lock(), std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hearth-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}
