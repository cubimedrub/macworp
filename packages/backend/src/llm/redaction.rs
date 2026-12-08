//! Removes what should not leave the server from a log before it goes to a provider.
//!
//! Best effort, not a guarantee: it masks the usual secrets (keys, tokens, passwords, URL
//! credentials), e-mail addresses and the user names in home directories. Host names, IP
//! addresses and project data in the log stay, so a self-hosted provider is the safer choice for
//! sensitive runs (ADR 0010).

use regex::Regex;
use std::sync::LazyLock;

/// One masking rule: what to find and what to put instead.
struct Rule {
    /// The pattern to find
    pattern: Regex,
    /// The replacement (may refer to capture groups)
    replacement: &'static str,
}

/// The rules, applied in order. Credentials come first so a later rule cannot cut one in half.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let rule = |pattern: &str, replacement: &'static str| Rule {
        pattern: Regex::new(pattern).expect("redaction pattern is valid"),
        replacement,
    };
    vec![
        // user:password@ inside a URL
        rule(
            r"(?i)([a-z][a-z0-9+.-]*://)[^/\s:@]+:[^/\s@]+@",
            "${1}<credentials>@",
        ),
        // Authorization headers and bearer tokens
        rule(r"(?i)\bBearer\s+[A-Za-z0-9._~+/=-]{8,}", "Bearer <secret>"),
        // name=value or name: value for names that hold secrets
        rule(
            r#"(?i)\b([a-z0-9_.-]*(?:password|passwd|secret|token|api[_-]?key|access[_-]?key|authorization)[a-z0-9_.-]*)(\s*[=:]\s*)("[^"]*"|'[^']*'|\S+)"#,
            "${1}${2}<secret>",
        ),
        // well-known token shapes
        rule(r"\bgh[pousr]_[A-Za-z0-9]{20,}", "<secret>"),
        rule(r"\bgithub_pat_[A-Za-z0-9_]{20,}", "<secret>"),
        rule(r"\bsk-[A-Za-z0-9_-]{16,}", "<secret>"),
        rule(r"\bAKIA[0-9A-Z]{16}\b", "<secret>"),
        rule(r"\bxox[abprs]-[A-Za-z0-9-]{10,}", "<secret>"),
        rule(
            r"\beyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+",
            "<secret>",
        ),
        // e-mail addresses
        rule(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}", "<email>"),
        // user names in home directories
        rule(r"(/home/|/Users/)[^/\s]+", "${1}<user>"),
        rule(r"(?i)([A-Z]:\\Users\\)[^\\\s]+", "${1}<user>"),
    ]
});

/// Masks secrets, e-mail addresses and home directory user names in `text`.
///
/// # Arguments
/// * `text` - a piece of a log
pub fn redact(text: &str) -> String {
    let mut text = text.to_string();
    for rule in RULES.iter() {
        text = rule
            .pattern
            .replace_all(&text, rule.replacement)
            .into_owned();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::redact;

    /// Each kind of secret disappears and the rest of the line stays.
    #[test]
    fn masks_secrets() {
        for (input, gone) in [
            (
                "curl -H 'Authorization: Bearer abcdef123456'",
                "abcdef123456",
            ),
            ("export API_KEY=hunter2hunter2", "hunter2hunter2"),
            ("password: \"my secret phrase\"", "my secret phrase"),
            ("git clone https://bob:s3cret@example.org/r.git", "s3cret"),
            ("token ghp_0123456789abcdefghijABCDEFGHIJ", "ghp_0123456789"),
            ("key sk-abcdefghijklmnop1234", "sk-abcdefghijklmnop1234"),
            ("aws AKIAABCDEFGHIJKLMNOP", "AKIAABCDEFGHIJKLMNOP"),
            ("jwt eyJhbGciOi.eyJzdWIiOi.c2lnbmF0dXJl", "eyJhbGciOi"),
        ] {
            let output = redact(input);
            assert!(!output.contains(gone), "`{input}` became `{output}`");
            assert!(output.contains('<'), "`{output}` has no mask");
        }
    }

    /// E-mail addresses and the names in home directories are masked, the paths stay.
    #[test]
    fn masks_people() {
        assert_eq!(redact("mail alice@example.org now"), "mail <email> now");
        assert_eq!(
            redact("open /home/alice/data/x.fastq and /Users/bob/y"),
            "open /home/<user>/data/x.fastq and /Users/<user>/y"
        );
        assert_eq!(
            redact(r"read C:\Users\Carol\data.csv"),
            r"read C:\Users\<user>\data.csv"
        );
    }

    /// An ordinary error line is not changed.
    #[test]
    fn leaves_plain_lines() {
        let line = "ERROR ~ Process `ALIGN (3)` terminated with an error exit status (137)";
        assert_eq!(redact(line), line);
    }
}
