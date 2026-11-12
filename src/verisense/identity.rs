//! A Verisense's identity as a host handles it outside a production configuration: the pairing
//! PIN from its ID, the fixed passkey of a passkey ID, the name it advertises split into its parts
//! and built back, the MAC ID from that name, and the short tag a host puts in file names.
//!
//! `payloads::ProductionConfig` gives the same from a configuration read from the device
//! (`advertised_name`, `clinical_trial_passkey`). These work from text a host already has: a
//! scanned name, an ID typed in or printed on a label. The text is trimmed of whitespace first.

/// Whitespace, and the byte-order mark, trimmed from both ends.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}')
}

/// The six-digit PIN a Verisense with no passkey, passkey ID or prefix set pairs with (the
/// clinical trials passkey, hal_sd_nus.c handlePasskeyState), from its ID: the ID's 2nd, 4th and
/// 6th hex digits, each modulo 10, then its last two hex digits as a number in three decimal
/// digits. For a 12-digit ID it is `ProductionConfig::clinical_trial_passkey`. A leading
/// `Verisense-` (in any case) is dropped; refused unless what is left is at least 8 hex digits.
/// A digit from A to F gives 0 to 5, as the firmware gives it: a BLE passkey is decimal digits.
pub fn pairing_pin(unique_id: &str) -> Result<String, String> {
    let id = trim(unique_id);
    let id = match id.get(..10) {
        Some(head) if head.eq_ignore_ascii_case("Verisense-") => &id[10..],
        _ => id,
    };
    if id.len() < 8 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!(
            "the ID {:?} is not a Verisense ID: at least 8 hex digits",
            unique_id
        ));
    }
    let digit = |i: usize| {
        (id.as_bytes()[i] as char)
            .to_digit(16)
            .expect("a hex digit")
            % 10
    };
    let last = u8::from_str_radix(&id[id.len() - 2..], 16).expect("two hex digits");
    Ok(format!("{}{}{}{:03}", digit(1), digit(3), digit(5), last))
}

/// The fixed passkey a passkey ID stands for, where it has one: "01" pairs with "123456"
/// (docs/VERISENSE_PRODUCTION_CONFIGURATION.md). None for any other ID: "00" and an ID not set
/// have no passkey to write, and a host leaves the configuration's passkey unset.
pub fn default_passkey_for_id(passkey_id: &str) -> Option<&'static str> {
    match trim(passkey_id) {
        "01" => Some("123456"),
        _ => None,
    }
}

/// The parts of the name a Verisense advertises: `<prefix>-<passkey ID>-<ID>`, such as
/// `Verisense-01-2107150342A9`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdvertisedName {
    /// The production configuration's name prefix, normally `Verisense`. It may hold dashes.
    pub prefix: String,
    /// The two characters of the passkey ID.
    pub passkey_id: String,
    /// The 12 hex digits of the ID: the manufacturing order number, then the MAC ID.
    pub unique_id: String,
}

impl AdvertisedName {
    /// The name: the parts, each trimmed, joined by dashes. None where any part is empty, as it
    /// is from a blank or erased configuration. `ProductionConfig::advertised_name` is the name the
    /// firmware builds from a configuration, which leaves out a passkey ID that is not set.
    pub fn build(&self) -> Option<String> {
        let (prefix, passkey_id, unique_id) = (
            trim(&self.prefix),
            trim(&self.passkey_id),
            trim(&self.unique_id),
        );
        if prefix.is_empty() || passkey_id.is_empty() || unique_id.is_empty() {
            return None;
        }
        Some(format!("{}-{}-{}", prefix, passkey_id, unique_id))
    }

    /// A name split into its parts at its dashes: the last part is the ID, the one before it the
    /// passkey ID, and all before them the prefix, dashes included. None unless the name has at
    /// least three parts, none of them empty: a name without a passkey ID
    /// (`Verisense-2107150342A9`) is not split.
    pub fn parse(name: &str) -> Option<AdvertisedName> {
        let tokens: Vec<&str> = trim(name).split('-').collect();
        if tokens.len() < 3 {
            return None;
        }
        let unique_id = tokens[tokens.len() - 1];
        let passkey_id = tokens[tokens.len() - 2];
        let prefix = tokens[..tokens.len() - 2].join("-");
        if prefix.is_empty() || passkey_id.is_empty() || unique_id.is_empty() {
            return None;
        }
        Some(AdvertisedName {
            prefix,
            passkey_id: passkey_id.to_string(),
            unique_id: unique_id.to_string(),
        })
    }
}

/// The four-hex-digit MAC ID at the end of an advertised name, in upper case: the hex digits of
/// its last dash-separated part, the last four of them. None where that part has fewer than four.
pub fn mac_id_from_name(name: &str) -> Option<String> {
    let tail = trim(name).rsplit('-').next().unwrap_or("");
    let hex: Vec<char> = tail
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (hex.len() >= 4).then(|| hex[hex.len() - 4..].iter().collect())
}

/// The short tag a host puts in a device's file names: the last four hex digits anywhere in an
/// ID or an advertised name, in upper case. Empty where it holds fewer than four, so that a host
/// can leave the tag out.
pub fn device_file_tag(id_or_name: &str) -> String {
    let hex: Vec<char> = id_or_name
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if hex.len() < 4 {
        return String::new();
    }
    hex[hex.len() - 4..]
        .iter()
        .map(|c| c.to_ascii_uppercase())
        .collect()
}
