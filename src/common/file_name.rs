//! Whether a name read off a device's card is one a host can give a file or folder: the rule
//! every family's download applies before writing anything.

/// Why `name`, one entry's name on the card, is not a name a file or folder on the host can have,
/// so that a host could be made to write outside the folder it chose: empty; `.` or `..`, or any
/// other name ending in a dot or a space, which Windows drops; a `/`, a `\`, a `:`, a `*`, a `?`,
/// a `"`, a `<`, a `>`, a `|` or a control character; or a name Windows keeps for a device (`CON`,
/// `PRN`, `AUX`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, with any extension). A FAT card holds
/// none of these (its long names exclude the same characters and drop a trailing dot or space), so
/// only a device that is not what it says sends one. None for a name a host can use.
pub fn name_problem(name: &str) -> Option<String> {
    if name.is_empty() {
        return Some("an empty name".into());
    }
    if name == "." || name == ".." {
        return Some(format!("`{}` would leave the folder it is in", name));
    }
    if name.ends_with(['.', ' ']) {
        return Some(format!("`{}` ends in a dot or a space, which a host drops", name));
    }
    if let Some(c) = name.chars().find(|c| {
        c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Some(format!("`{}` holds {:?}, which a host's file name cannot", name, c));
    }
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if device {
        return Some(format!("`{}` is a name Windows keeps for a device", name));
    }
    None
}
