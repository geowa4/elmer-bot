use super::utils::truncate_for_discord;
use super::{query_with_fallback, Context, Error};

/// The /ask-elmer slash command
#[poise::command(slash_command, rename = "ask-elmer")]
pub(super) async fn ask_elmer(
    ctx: Context<'_>,
    #[description = "Your question for Elmer"] question: String,
) -> Result<(), Error> {
    ctx.defer().await?;

    let response = query_with_fallback(&ctx.data().core, &question).await;

    ctx.say(&truncate_for_discord(&response)).await?;
    Ok(())
}

/// Help command showing available commands
#[poise::command(slash_command, prefix_command)]
pub(super) async fn help(
    ctx: Context<'_>,
    #[description = "Command to get help for"]
    #[autocomplete = "poise::builtins::autocomplete_command"]
    command: Option<String>,
) -> Result<(), Error> {
    poise::builtins::help(
        ctx,
        command.as_deref(),
        poise::builtins::HelpConfiguration::default(),
    )
    .await?;
    Ok(())
}
