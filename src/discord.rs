use crate::core::AppCore;
use anyhow::Result;
use poise::serenity_prelude as serenity;
use serenity::FullEvent;
use std::sync::Arc;

/// Shared data available to all commands and handlers
pub struct Data {
    pub core: Arc<AppCore>,
}

type Error = Box<dyn std::error::Error + Send + Sync>;
type Context<'a> = poise::Context<'a, Data, Error>;

/// Truncate a response to fit Discord's 2000 character limit.
/// Uses char boundaries to avoid panicking on multi-byte UTF-8.
pub fn truncate_for_discord(response: &str) -> String {
    if response.chars().count() > 1900 {
        let truncated: String = response.chars().take(1900).collect();
        format!("{}...\n\n*[Response truncated]*", truncated)
    } else {
        response.to_string()
    }
}

/// Extract the question from a mention message by stripping bot and role mentions
pub fn extract_question(content: &str, bot_id: serenity::UserId) -> String {
    let stripped = content
        .replace(&format!("<@{}>", bot_id), "")
        .replace(&format!("<@!{}>", bot_id), "");
    // Strip role mentions like <@&123456789>
    strip_role_mentions(&stripped).trim().to_string()
}

/// Strip Discord role mention patterns (`<@&ROLE_ID>`) from text
fn strip_role_mentions(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            // Check for <@& pattern
            let mut buf = String::from(c);
            let mut is_role_mention = false;
            if chars.peek() == Some(&'@') {
                buf.push(chars.next().unwrap());
                if chars.peek() == Some(&'&') {
                    buf.push(chars.next().unwrap());
                    // Consume digits
                    let mut has_digits = false;
                    while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                        buf.push(chars.next().unwrap());
                        has_digits = true;
                    }
                    if has_digits && chars.peek() == Some(&'>') {
                        chars.next(); // consume '>'
                        is_role_mention = true;
                    }
                }
            }
            if !is_role_mention {
                result.push_str(&buf);
            }
        } else {
            result.push(c);
        }
    }
    result
}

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

/// The /ask-elmer slash command
#[poise::command(slash_command, rename = "ask-elmer")]
pub async fn ask_elmer(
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
pub async fn help(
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

/// Event handler for @mentions and other events
async fn event_handler(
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
                tracing::info!("Mention detected from {}: {}", new_message.author.name, new_message.content);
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
            "Hi! Ask me anything about the docs, or use `/ask-elmer`",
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
async fn on_error(error: poise::FrameworkError<'_, Data, Error>) {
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

/// Run the Discord bot
pub async fn run_discord_bot(token: String, core: Arc<AppCore>) -> Result<()> {
    let intents = serenity::GatewayIntents::non_privileged()
        | serenity::GatewayIntents::MESSAGE_CONTENT
        | serenity::GatewayIntents::GUILD_MESSAGES
        | serenity::GatewayIntents::DIRECT_MESSAGES;

    let framework = poise::Framework::builder()
        .options(poise::FrameworkOptions {
            commands: vec![ask_elmer(), help()],
            on_error: |error| Box::pin(on_error(error)),
            event_handler: |ctx, event, framework, data| {
                Box::pin(event_handler(ctx, event, framework, data))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_truncate_for_discord_short() {
        let input = "Hello, world!";
        assert_eq!(truncate_for_discord(input), "Hello, world!");
    }

    #[test]
    fn test_truncate_for_discord_exact_boundary() {
        let input = "a".repeat(1900);
        assert_eq!(truncate_for_discord(&input), input);
    }

    #[test]
    fn test_truncate_for_discord_long() {
        let input = "a".repeat(2000);
        let result = truncate_for_discord(&input);
        assert!(result.len() < 2000);
        assert!(result.ends_with("*[Response truncated]*"));
        assert!(result.starts_with(&"a".repeat(1900)));
    }

    #[test]
    fn test_truncate_for_discord_multibyte() {
        // Each char is 3 bytes in UTF-8; should not panic
        let input = "\u{00e9}".repeat(2000); // 'é' is 2 bytes, 2000 chars
        let result = truncate_for_discord(&input);
        assert!(result.ends_with("*[Response truncated]*"));
    }

    #[test]
    fn test_extract_question_normal_mention() {
        let bot_id = serenity::UserId::new(123456789);
        let content = "<@123456789> What is Rust?";
        assert_eq!(extract_question(content, bot_id), "What is Rust?");
    }

    #[test]
    fn test_extract_question_nickname_mention() {
        let bot_id = serenity::UserId::new(123456789);
        let content = "<@!123456789> What is Rust?";
        assert_eq!(extract_question(content, bot_id), "What is Rust?");
    }

    #[test]
    fn test_extract_question_empty() {
        let bot_id = serenity::UserId::new(123456789);
        let content = "<@123456789>";
        assert_eq!(extract_question(content, bot_id), "");
    }

    #[test]
    fn test_extract_question_with_extra_spaces() {
        let bot_id = serenity::UserId::new(123456789);
        let content = "<@123456789>   How does RAG work?  ";
        assert_eq!(extract_question(content, bot_id), "How does RAG work?");
    }

    #[test]
    fn test_extract_question_role_mention() {
        let bot_id = serenity::UserId::new(123456789);
        let content = "<@&987654321> What is Rust?";
        assert_eq!(extract_question(content, bot_id), "What is Rust?");
    }

    #[test]
    fn test_extract_question_mixed_mentions() {
        let bot_id = serenity::UserId::new(123456789);
        let content = "<@123456789> <@&987654321> What is Rust?";
        assert_eq!(extract_question(content, bot_id), "What is Rust?");
    }

    #[test]
    fn test_strip_role_mentions_no_match() {
        assert_eq!(strip_role_mentions("hello world"), "hello world");
        assert_eq!(strip_role_mentions("<@123>"), "<@123>");
        assert_eq!(strip_role_mentions("<@&>"), "<@&>");
    }

    #[test]
    fn test_strip_role_mentions_multiple() {
        assert_eq!(strip_role_mentions("<@&111> hi <@&222>"), " hi ");
    }
}
