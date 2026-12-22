//! The Bluetooth module a Shimmer3 or Shimmer3R carries, named the way every host shows it.
//!
//! `read_bluetooth_module_version` gives the text the firmware read from its module, whole: an
//! RN41's, RN42's or RN4678's banner on a Shimmer3, and on a Shimmer3R a line the firmware writes
//! from the IF820's version record (`CYW20820 app=v01.04.18.18, stack=…`). `label` turns any of
//! them into one short name, so that every app shows a module the same way:
//!
//! | Module | Label |
//! |---|---|
//! | IF820, a public release | `IF820 v1.4.18.18` |
//! | IF820, an Infineon test build | `IF820 v1.4.18.18 test_249` |
//! | RN42, RN4678 | `RN42 v4.77`, `RN4678 v1.23` |
//!
//! The name is the module's, not its chip's: the IF820 is Ezurio's module around Infineon's
//! CYW20820, as the RN modules are Microchip's. The IF820's version is written as Ezurio writes it,
//! without the firmware's zero padding, and a test build's name as the module's own boot banner
//! gives it (`if820_build`). The RN modules' banners and names are the Java driver's table
//! (`BluetoothModuleVersionDetails.BT_MODULE_VERSION`).

/// The RN modules a Shimmer3 has shipped with: the text the Java driver looks for in a banner, the
/// module, and its version. The first match wins, as in the driver.
const RN_MODULES: &[(&str, &str, &str)] = &[
    ("Ver 4.77 05", "RN41", "4.77"),
    ("Ver 4.77 RN-42", "RN42", "4.77"),
    ("Ver 6.15 04", "RN42", "6.15"),
    ("RN4678 V1.00.5 ", "RN4678", "1.00.5"),
    ("RN4678 V1.11.00 ", "RN4678", "1.11.0"),
    ("RN4678 V1.13.5 ", "RN4678", "1.13.5"),
    ("RN4678 V1.22 ", "RN4678", "1.22"),
    ("RN4678 V1.23 ", "RN4678", "1.23"),
];

/// A Bluetooth module, as its version text names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothModule {
    /// "IF820", "RN4678", "RN42" or "RN41".
    pub model: &'static str,
    /// "1.4.18.18", "1.23".
    pub version: String,
    /// An Infineon test build's name, such as "test_249"; None for a public release.
    pub build: Option<String>,
}

impl BluetoothModule {
    /// "IF820 v1.4.18.18", with " test_249" after it for a test build.
    pub fn label(&self) -> String {
        match &self.build {
            Some(build) => format!("{} v{} {}", self.model, self.version, build),
            None => format!("{} v{}", self.model, self.version),
        }
    }
}

/// An IF820's version, as a Shimmer3R's line gives it (`CYW20820 app=v01.04.18.18, stack=…`, the
/// fields printed `%02d`): "1.4.18.18". None for any other module, or a text not read.
pub fn if820_version(text: &str) -> Option<String> {
    let at = text.find("CYW20820")?;
    let rest = text[at + "CYW20820".len()..].trim_start();
    let rest = rest.strip_prefix("app=v")?;
    let fields: Vec<&str> = rest.split([',', ' ']).next()?.split('.').collect();
    let number = |f: &&str| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit());
    if fields.len() != 4 || !fields.iter().all(number) {
        return None;
    }
    let numbers: Vec<String> = fields.iter().map(|f| f.trim_start_matches('0').to_string()).collect();
    Some(numbers.iter().map(|n| if n.is_empty() { "0" } else { n }).collect::<Vec<_>>().join("."))
}

/// The Infineon test build an IF820 runs, as a Shimmer3R's line names it (`…, build=test_249`):
/// "test_249". None for a public release, which the firmware gives no name, and for any other
/// module.
///
/// Every build of one EZ-Serial version reports the same `app=` version, so this name is the only
/// thing that tells them apart. A Shimmer3R adds it from LogAndStream v1.01.027, the name its
/// module's boot banner gives between the version and the build date. Earlier releases add
/// nothing, so their module reads as a public release.
pub fn if820_build(text: &str) -> Option<String> {
    if820_version(text)?;
    let at = text.find("CYW20820")?;
    let rest = &text[at..];
    let start = rest.find(", build=")? + ", build=".len();
    let name: String = rest[start..]
        .chars()
        .take_while(|c| *c != ',' && *c != '\0' && !c.is_whitespace())
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The module a version text names, or None for a text no rule knows, and for an empty one.
pub fn identify(text: &str) -> Option<BluetoothModule> {
    if let Some(version) = if820_version(text) {
        return Some(BluetoothModule {
            model: "IF820",
            version,
            build: if820_build(text),
        });
    }
    RN_MODULES
        .iter()
        .find(|(banner, _, _)| text.contains(banner))
        .map(|(_, model, version)| BluetoothModule {
            model,
            version: (*version).into(),
            build: None,
        })
}

/// The module's label, as every host shows it: `IF820 v1.4.18.18 test_249`, `RN4678 v1.23`.
/// A text no rule knows is shown as it came, on one line: its line breaks and runs of spaces become
/// one space, and the NULs a fixed buffer leaves are dropped. None for an empty text, a module the
/// firmware never read.
pub fn label(text: &str) -> Option<String> {
    if let Some(module) = identify(text) {
        return Some(module.label());
    }
    let one_line = text
        .split(|c: char| c.is_whitespace() || c == '\0')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!one_line.is_empty()).then_some(one_line)
}
