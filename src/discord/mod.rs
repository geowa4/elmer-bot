mod commands;
mod events;
mod utils;

use crate::core::AppCore;
use anyhow::Result;
use poise::serenity_prelude as serenity;
use std::sync::Arc;

/// Shared data available to all commands and handlers
pub struct Data {
    pub core: Arc<AppCore>,
}

type Error = Box<dyn std::error::Error + Send + Sync>;
type Context<'a> = poise::Context<'a, Data, Error>;

/// Query the core and return a user-friendly response, logging errors server-side
async fn query_with_fallback(core: &AppCore, question: &str) -> String {
    match core.query(question).await {
        Ok(answer) => answer,
        Err(e) => {
            tracing::warn!("Query failed: {}", e);
            "Sorry, I ran into an error processing your question. Please try again later."
                .to_string()
        }
    }
}

/// Run the Discord bot
pub async fn run_discord_bot(token: String, core: Arc<AppCore>) -> Result<()> {
    let intents = serenity::GatewayIntents::non_privileged()
        | serenity::GatewayIntents::MESSAGE_CONTENT
        | serenity::GatewayIntents::GUILD_MESSAGES
        | serenity::GatewayIntents::DIRECT_MESSAGES;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![commands::ask_elmer(), commands::help()],
            on_error: |error| Box::pin(events::on_error(error)),
            event_handler: |ctx, event, framework, data| {
                Box::pin(events::event_handler(ctx, event, framework, data))
            },
            prefix_options: poise::PrefixFrameworkOptions {
                mention_as_prefix: false,
                ..Default::default()
            },
            ..Default::default()
        })
        .setup(|ctx, _ready, framework| {
            Box::pin(async move {
                poise::builtins::register_globally(ctx, &framework.options().commands).await?;
                tracing::info!("Slash commands registered globally");
                Ok(Data { core })
            })
        })
        .build();

    let mut client = serenity::ClientBuilder::new(token, intents)
        .framework(framework)
        .await?;

    client.start().await?;
    Ok(())
}
