//! A setting a device's configuration holds, read and set by name: the one shape every
//! family's configuration under edit gives a host.

/// A setting the configuration bytes hold, read and set by name (`Configuration::settings`).
#[derive(Debug)]
pub struct Setting {
    /// Its name, the same in every release and binding: snake_case.
    pub key: &'static str,
    /// What the Java driver calls it (its configuration label), for display.
    pub label: &'static str,
    /// The values it takes where it is a choice, each with the Java's label; empty for a number
    /// or text.
    pub options: &'static [(i64, &'static str)],
    /// Text rather than a number: a name.
    pub text: bool,
    /// Why it can be read but not set, where it cannot.
    pub read_only: Option<&'static str>,
    /// A rate's value in Hz for each option that is one, by its value; empty for any other setting.
    /// The labels say the same, as the Java driver words them ("12.5Hz"), but a host reads the
    /// rate from here.
    pub rates_hz: &'static [(i64, f64)],
}
