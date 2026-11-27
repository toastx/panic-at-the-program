//! Long-form pages, `panic explain <error>`, the way `rustc --explain` works:
//! what an error means, its common causes ranked by how often each was the fix
//! on Solana Stack Exchange, and code that shows the fix.

macro_rules! pages {
    ($($id:literal),+ $(,)?) => {
        &[$(($id, include_str!(concat!("explain/", $id, ".md")))),+]
    };
}

const PAGES: &[(&str, &str)] = pages![
    "anchor.101",
    "anchor.102",
    "anchor.2006",
    "anchor.3003",
    "anchor.3007",
    "anchor.3012",
    "runtime.BlockhashNotFound",
    "runtime.IncorrectProgramId",
    "runtime.InsufficientFundsForRent",
    "runtime.InvalidAccountData",
    "runtime.InvalidInstructionData",
    "runtime.MissingAccount",
    "runtime.NotEnoughAccountKeys",
    "runtime.PrivilegeEscalation",
    "runtime.ProgramFailedToComplete",
];

/// The page for a diagnostic id, as `DiagnosticId` displays it.
pub fn page(id: &str) -> Option<&'static str> {
    PAGES.iter().find(|(key, _)| *key == id).map(|(_, page)| *page)
}

/// Every page's id and the error's name, from its heading.
pub fn index() -> impl Iterator<Item = (&'static str, &'static str)> {
    PAGES.iter().map(|(id, page)| (*id, name(page)))
}

/// `# error[anchor.2006]: ConstraintSeeds` → `ConstraintSeeds`.
fn name(page: &str) -> &str {
    page.lines()
        .next()
        .and_then(|line| line.split_once("]: "))
        .map_or("", |(_, name)| name)
}

/// The page for what someone typed: an id, a name, an Anchor code in decimal
/// or hex, or the text the runtime prints.
pub fn lookup(query: &str) -> Option<(&'static str, &'static str)> {
    let query = query.trim();
    // A pasted message carries its code anywhere: `custom program error: 0x7d6`.
    let code = match query.split_once("0x") {
        Some((_, hex)) => {
            let digits: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
            u32::from_str_radix(&digits, 16).ok()
        }
        None => query.parse().ok(),
    };
    let ids = [
        Some(query.to_string()),
        code.map(|code| format!("anchor.{code}")),
        Some(format!("runtime.{query}")),
        super::solana::variant(query).map(|name| format!("runtime.{name}")),
    ];
    ids.iter()
        .flatten()
        .find_map(|id| PAGES.iter().find(|(key, _)| key == id))
        .or_else(|| PAGES.iter().find(|(_, page)| name(page).eq_ignore_ascii_case(query)))
        .copied()
}
