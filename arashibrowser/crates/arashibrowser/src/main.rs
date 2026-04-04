mod gui;
mod logic;
mod memory;
mod profile;
mod servo;
mod shields;
mod tasks;

use anyhow::Result;
use arashi_core::{example_research_workflow, AgentProfile, ArashiManifest};
use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(name = "arashibrowser")]
#[command(about = "Privacy-first desktop browser shell and agent runtime for Arashi")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    Launch {
        #[arg(long)]
        url: Option<String>,
    },
    Describe,
    Manifest {
        #[arg(long)]
        pretty: bool,
    },
    ValidateExampleWorkflow,
    Plan {
        #[arg(long)]
        goal: String,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let manifest = ArashiManifest::privacy_first();

    match cli.command {
        None => gui::launch(None)?,
        Some(Command::Launch { url }) => gui::launch(url)?,
        Some(Command::Describe) => {
            println!("{}", manifest.summary());
            println!(
                "Crypto removed: {} | Local-first agent: {}",
                manifest.validates_no_crypto_surface(),
                manifest.agent.execution_mode == arashi_core::AgentExecutionMode::LocalOnly,
            );
        }
        Some(Command::Manifest { pretty }) => {
            if pretty {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                println!("{}", serde_json::to_string(&manifest)?);
            }
        }
        Some(Command::ValidateExampleWorkflow) => {
            let workflow = example_research_workflow();
            workflow.validate(&manifest.agent)?;
            println!("workflow '{}' is valid", workflow.name);
        }
        Some(Command::Plan { goal }) => {
            let profile = AgentProfile::local_first();
            let plan = profile.plan_for_goal(&goal);
            println!("{}", serde_json::to_string_pretty(&plan)?);
        }
    }

    Ok(())
}
