use super::utils::{extract_question, truncate_for_discord};
use super::{query_with_fallback, Data, Error};
use poise::serenity_prelude as serenity;
use serenity::FullEvent;

/// Event handler for @mentions and other events
pub(super) async fn event_handler(
    ctx: &serenity::Context,
    event: &FullEvent,
    _framework: poise::FrameworkContext<'_, Data, Error>,
    data: &Data,
) -> Result<(), Error> {
    tracing::debug!(event = event.snake_case_name(), "Event received");
    match event {
        FullEvent::Ready { data_about_bot } => {
            tracing::info!("Bot connected as {}", data_about_bot.user.name);
        }
        FullEvent::Message { new_message } => {
            if new_message.author.bot {
                return Ok(());
            }

            let bot_id = ctx.cache.current_user().id;
            let role_mentioned = new_message.guild_id.is_some_and(|guild_id| {
                ctx.cache
                    .guild(guild_id)
                    .and_then(|guild| {
                        guild.members.get(&bot_id).map(|member| {
                            new_message
                                .mention_roles
                                .iter()
                                .any(|r| member.roles.contains(r))
                        })
                    })
                    .unwrap_or(false)
            });
            let mentioned = new_message.mentions.iter().any(|u| u.id == bot_id)
                || new_message.content.contains(&format!("<@{}>", bot_id))
                || new_message.content.contains(&format!("<@!{}>", bot_id))
                || role_mentioned;

            if mentioned {
                tracing::debug!("Mention detected from {}: {}", new_message.author.name, new_message.content);
                if let Err(e) = handle_mention(ctx, new_message, data, bot_id).await {
                    tracing::error!("Failed to handle mention: {}", e);
                    let _ = new_message
                        .reply(
                            &ctx.http,
                            "Sorry, something went wrong processing your message.",
                        )
                        .await;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

/// Handle @mention messages
async fn handle_mention(
    ctx: &serenity::Context,
    msg: &serenity::Message,
    data: &Data,
    bot_id: serenity::UserId,
) -> Result<(), Error> {
    let question = extract_question(&msg.content, bot_id);

    if question.is_empty() {
        msg.reply(
            &ctx.http,
            "Hi! Ask me anything about amateur radio, or use `/ask-elmer`",
        )
        .await?;
        return Ok(());
    }

    let typing = msg.channel_id.start_typing(&ctx.http);

    let response = query_with_fallback(&data.core, &question).await;
    drop(typing);

    msg.reply(&ctx.http, &truncate_for_discord(&response))
        .await?;
    Ok(())
}

/// Error handler for poise framework
pub(super) async fn on_error(error: poise::FrameworkError<'_, Data, Error>) {
    match error {
        poise::FrameworkError::Setup { error, .. } => {
            panic!("Failed to start bot: {:?}", error);
        }
        poise::FrameworkError::Command { error, ctx, .. } => {
            tracing::error!("Command error: {:?}", error);
            let _ = ctx.say("Something went wrong. Please try again.").await;
        }
        error => {
            if let Err(e) = poise::builtins::on_error(error).await {
                tracing::error!("Error handling error: {}", e);
            }
        }
    }
}
