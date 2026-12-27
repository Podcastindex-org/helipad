const MAX_PRINTED_CHARS: usize = 500;

/// Shorten untrusted text and replace its control characters so it's safe to print.
pub fn printable(text: &str) -> String {
    let mut printed: String = text.chars()
        .take(MAX_PRINTED_CHARS)
        .map(|c| if c.is_control() { char::REPLACEMENT_CHARACTER } else { c })
        .collect();

    if text.chars().nth(MAX_PRINTED_CHARS).is_some() {
        printed.push_str("...");
    }

    printed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_shortens_and_strips_control_characters() {
        assert_eq!(printable("a\x1b[31m\nb"), "a\u{fffd}[31m\u{fffd}b");
        assert_eq!(printable(&"x".repeat(MAX_PRINTED_CHARS + 1)), format!("{}...", "x".repeat(MAX_PRINTED_CHARS)));
    }
}
