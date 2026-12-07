//! Checks shared by the hub types: ids, catalog text and placeholder mail domains.

use super::error::HubError;

/// Longest accepted entry id, in characters.
pub const ID_MAX_LENGTH: usize = 64;

/// Checks an entry id: 1 to [`ID_MAX_LENGTH`] lowercase ASCII letters, digits or `-`, not
/// starting or ending with `-`. The id is the file name of the entry and part of a URL, so
/// nothing that could address another file is accepted.
///
/// # Arguments
/// * `id` - the id as given, not trimmed
pub fn validate_id(id: &str) -> Result<(), HubError> {
    let valid = !id.is_empty()
        && id.len() <= ID_MAX_LENGTH
        && !id.starts_with('-')
        && !id.ends_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    if valid {
        Ok(())
    } else {
        Err(HubError::Rule(format!(
            "The id `{id}` must have 1 to {ID_MAX_LENGTH} lowercase letters, digits or `-` and not start or end with `-`"
        )))
    }
}

/// Checks free text shown in the catalog: not blank, at most `max` characters, no control
/// characters (it is shown as text, never as markup).
///
/// # Arguments
/// * `what` - name of the field for the message
/// * `text` - the value
/// * `max` - longest accepted length in characters
pub(super) fn validate_text(what: &str, text: &str, max: usize) -> Result<(), HubError> {
    if text.trim().is_empty() {
        return Err(HubError::Rule(format!("The {what} must not be empty")));
    }
    if text.chars().count() > max {
        return Err(HubError::Rule(format!(
            "The {what} must have at most {max} characters"
        )));
    }
    if text.chars().any(char::is_control) {
        return Err(HubError::Rule(format!(
            "The {what} must not contain control characters"
        )));
    }
    Ok(())
}

/// Whether the domain of an address is one that cannot receive mail by design (`example.com`,
/// `*.test`, `localhost`, ...), which marks a placeholder.
///
/// # Arguments
/// * `domain` - the part after the `@`, already validated
pub(super) fn is_placeholder_domain(domain: &str) -> bool {
    let labels: Vec<String> = domain.split('.').map(str::to_ascii_lowercase).collect();
    let top_level = labels.last().map(String::as_str).unwrap_or_default();
    let second_level = labels
        .len()
        .checked_sub(2)
        .and_then(|index| labels.get(index))
        .map(String::as_str)
        .unwrap_or_default();
    matches!(
        top_level,
        "test" | "invalid" | "localhost" | "example" | "local"
    ) || second_level == "example"
}

#[cfg(test)]
/// Tests of the shared checks.
mod tests {
    use super::*;

    /// Ids are safe file names.
    #[test]
    fn ids() {
        for id in ["a", "rna-seq-2", "0"] {
            assert_eq!(validate_id(id), Ok(()), "{id}");
        }
        for id in [
            "",
            "-a",
            "a-",
            "A",
            "a_b",
            "a/b",
            "..",
            "a.b",
            &"a".repeat(ID_MAX_LENGTH + 1),
        ] {
            assert!(validate_id(id).is_err(), "{id:?}");
        }
    }
}
