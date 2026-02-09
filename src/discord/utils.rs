use poise::serenity_prelude as serenity;

/// Truncate a response to fit Discord's 2000 character limit.
/// Uses char boundaries to avoid panicking on multi-byte UTF-8.
pub(super) fn truncate_for_discord(response: &str) -> String {
    if response.chars().count() > 1900 {
        let truncated: String = response.chars().take(1900).collect();
        format!("{}...\n\n*[Response truncated]*", truncated)
    } else {
        response.to_string()
    }
}

/// Extract the question from a mention message by stripping bot and role mentions
pub(super) fn extract_question(content: &str, bot_id: serenity::UserId) -> String {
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
