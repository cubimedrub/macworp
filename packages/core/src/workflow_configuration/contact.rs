//! The responsible contact of a workflow integration: an e-mail address and an optional name of
//! the person or institute. MAcWorP only shows them (with a `mailto:` link), it never sends mail.

/// Longest accepted address, in bytes (the limit of RFC 5321 paths).
pub const EMAIL_MAX_LENGTH: usize = 254;

/// Longest accepted local part (before the `@`), in bytes.
const LOCAL_PART_MAX_LENGTH: usize = 64;

/// Longest accepted contact name, in characters.
pub const NAME_MAX_LENGTH: usize = 100;

/// Characters besides ASCII letters and digits allowed in the local part.
const LOCAL_PART_SPECIAL: &str = "!#$%&'*+/=?^_`{|}~.-";

/// Checks that `address` is one plain, syntactically valid e-mail address: `local@domain`, no
/// display name (`Name <a@b.c>`), no spaces or control characters, a domain with at least one dot
/// in ASCII (internationalised domains have to be given in their `xn--` form).
///
/// # Arguments
/// * `address` - the address as entered, not trimmed
pub fn validate_email(address: &str) -> Result<(), String> {
    if address.is_empty() || address.len() > EMAIL_MAX_LENGTH {
        return Err(format!(
            "The e-mail address must have 1 to {EMAIL_MAX_LENGTH} characters"
        ));
    }
    let invalid = || "The e-mail address is not valid".to_string();
    let (local, domain) = address.split_once('@').ok_or_else(invalid)?;
    if domain.contains('@') {
        return Err(invalid());
    }
    let local_valid = !local.is_empty()
        && local.len() <= LOCAL_PART_MAX_LENGTH
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || LOCAL_PART_SPECIAL.contains(c));
    let labels: Vec<&str> = domain.split('.').collect();
    let label_valid = |label: &&str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    let domain_valid = labels.len() >= 2
        && labels.iter().all(label_valid)
        && labels
            .last()
            .is_some_and(|tld| tld.len() >= 2 && tld.chars().any(|c| c.is_ascii_alphabetic()));
    if local_valid && domain_valid {
        Ok(())
    } else {
        Err(invalid())
    }
}

/// Checks the name of the contact: at most [`NAME_MAX_LENGTH`] characters, no control characters
/// (it is shown as text, never as markup).
///
/// # Arguments
/// * `name` - person or institute as entered
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.chars().count() > NAME_MAX_LENGTH {
        return Err(format!(
            "The contact name must have at most {NAME_MAX_LENGTH} characters"
        ));
    }
    if name.chars().any(char::is_control) {
        return Err("The contact name must not contain control characters".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plain addresses are accepted, including tags and subdomains.
    #[test]
    fn valid_addresses() {
        for address in [
            "a@b.de",
            "first.last+tag@lab.example.org",
            "o'brien@uni-bochum.de",
            "x_y@a-b.co.uk",
        ] {
            assert_eq!(validate_email(address), Ok(()), "{address}");
        }
    }

    /// Anything that is not one bare address is refused.
    #[test]
    fn invalid_addresses() {
        let long_local = format!("{}@b.de", "a".repeat(65));
        let too_long = format!("a@{}.de", "b".repeat(260));
        for address in [
            "",
            "plain",
            "a@b",
            "@b.de",
            "a@",
            "a@@b.de",
            "a@b@c.de",
            "Name <a@b.de>",
            "a b@c.de",
            "a@b .de",
            "a@b.de\n",
            "a@b.de,c@d.de",
            ".a@b.de",
            "a.@b.de",
            "a..b@c.de",
            "a@-b.de",
            "a@b-.de",
            "a@b..de",
            "a@b.1",
            "a@bücher.de",
            "ä@b.de",
            "<script>@b.de",
            &long_local,
            &too_long,
        ] {
            assert!(validate_email(address).is_err(), "{address:?}");
        }
    }

    /// Surrounding spaces are removed, a blank contact is unset, inner spaces stay.
    #[test]
    fn normalize_trims_and_unsets_blank() {
        let mut configuration = crate::workflow_configuration::WorkflowConfiguration::default();
        *configuration.contact_name_mut() = Some("  Dr. Jane  Doe ".into());
        *configuration.contact_email_mut() = Some("   ".into());
        configuration.normalize_contact();
        assert_eq!(configuration.contact_name(), Some("Dr. Jane  Doe"));
        assert_eq!(configuration.contact_email(), None);
    }

    /// Names: text of a sensible length without control characters.
    #[test]
    fn names() {
        assert_eq!(validate_name("Dr. Jörg Müller, MPI"), Ok(()));
        assert!(validate_name(&"a".repeat(101)).is_err());
        assert!(validate_name("a\nb").is_err());
    }
}
