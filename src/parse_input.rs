//! Input parsing helpers — blank lines, comments, quote-safe strip.

/// True when the line is empty or only whitespace after comment strip.
pub fn is_blank_or_comment(line: &str) -> bool {
    strip_comments(line).trim().is_empty()
}

/// Strip shell-style comments outside quotes.
///
/// - `# comment` and `cmd # trailing` are removed
/// - `#` inside single/double quotes is kept
/// - `#` that is not a comment-start (not at word boundary) is kept
///   so tokens like `https://example.com/#section` stay intact
pub fn strip_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;
    let mut at_word_start = true;

    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
                out.push(c);
                at_word_start = false;
            }
            '"' if !in_single => {
                in_double = !in_double;
                out.push(c);
                at_word_start = false;
            }
            '#' if !in_single && !in_double && at_word_start => {
                // Rest of line is a comment.
                break;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                out.push(c);
                at_word_start = true;
            }
            _ => {
                out.push(c);
                at_word_start = false;
            }
        }
    }

    // Trim trailing whitespace left before a stripped comment.
    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_only_is_blank() {
        assert!(is_blank_or_comment("# comment"));
        assert!(is_blank_or_comment("   # trailing"));
        assert!(is_blank_or_comment(""));
        assert!(is_blank_or_comment("   "));
    }

    #[test]
    fn strips_inline_comment() {
        assert_eq!(
            strip_comments("python3 -m http.server 4173 # Python"),
            "python3 -m http.server 4173"
        );
    }

    #[test]
    fn preserves_hash_in_quotes() {
        let echo_hash = "echo \"# valid text\"";
        assert_eq!(strip_comments(echo_hash), echo_hash);
        let open_url = "open \"https://example.com/#section\"";
        assert_eq!(strip_comments(open_url), open_url);
        assert_eq!(strip_comments("echo '# text'"), "echo '# text'");
    }

    #[test]
    fn preserves_hash_in_unquoted_url() {
        assert_eq!(
            strip_comments("open https://example.com/#section"),
            "open https://example.com/#section"
        );
    }

    #[test]
    fn preserves_mid_token_hash() {
        assert_eq!(strip_comments("echo foo#bar"), "echo foo#bar");
    }
}
