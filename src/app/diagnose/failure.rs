//! From the RPC's error value to a [`Failure`]: which instruction failed,
//! what the code means, and the notes the logs support.

use super::*;
use crate::app::errors::{self, Class, Known, anchor};
use crate::app::solana::{Node, Status};
use serde_json::Value;

/// The node that failed: the last one the runtime marked failed, or failing
/// that, the top-level instruction the error index points at.
fn failing_node(nodes: &[Node], instruction: Option<usize>) -> Option<usize> {
    nodes.iter().rposition(|n| n.status == Status::Failed).or_else(|| {
        let index = instruction?;
        nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.depth == 0)
            .nth(index)
            .map(|(i, _)| i)
    })
}

/// The accounts on a node that did not sign, as a readable list.
fn unsigned_accounts(node: &Node) -> Option<String> {
    let missing: Vec<String> = node
        .accounts
        .iter()
        .filter(|a| !a.signer)
        .map(|a| crate::ui::widgets::short(&a.key))
        .take(4)
        .collect();
    (!missing.is_empty()).then(|| missing.join(", "))
}

/// Whether this is one of Anchor's own equality checks, whose right side is the
/// value the program expected. Its other comparisons are `require_neq!`,
/// `require_keys_neq!`, `require_gt!` and `require_gte!`.
pub fn is_equality(id: &DiagnosticId) -> bool {
    matches!(id, DiagnosticId::Anchor(code) if !(2503..=2506).contains(code))
}

/// The pair a failed comparison logged. Only an equality check says which side
/// was wanted.
fn compared_note(id: &DiagnosticId, left: &str, right: &str) -> Option<Note> {
    let note = |text| Note::new(DiagnosticId::Log(LogId::ValueMismatch), Tier::Fix, text);
    if !is_equality(id) {
        return Some(note(format!(
            "the program compared two values and rejected them\nleft   {left}\nright  {right}"
        )));
    }
    (left != right).then(|| {
        note("the value the program expected differs from the one passed".to_string())
            .values(Some(right.to_string()), Some(left.to_string()))
    })
}

/// Notes that only Anchor's own log output can supply.
fn anchor_notes(id: &DiagnosticId, anchor: &anchor::Log) -> Vec<Note> {
    let mut out = Vec::new();
    if let Some((left, right)) = &anchor.compared {
        out.extend(compared_note(id, left, right));
    }
    if let Some(account) = &anchor.account {
        out.push(Note::new(
            DiagnosticId::Log(LogId::AccountConstraint),
            Tier::Span,
            format!("account `{account}` failed the constraint"),
        ));
    }
    out
}

pub fn failure(err: &Value, nodes: &[Node], logs: &[String], cu: u32, cu_limit: u32) -> Option<Failure> {
    if err.is_null() {
        return None;
    }
    let (instruction, code) = classify(err).unwrap_or((None, Code::Other(err.to_string())));
    let node = failing_node(nodes, instruction);
    let program = node.map(|i| nodes[i].program.as_str()).unwrap_or_default();

    let (id, mut headline, mut meaning, class, help) = describe(&code, program);
    let mut notes = Vec::new();

    // The program's own words beat our table when it logged them.
    let logs_slice = node.and_then(|i| logs.get(nodes[i].logs.clone())).unwrap_or(logs);
    let anchor = anchor::log(logs_slice);
    // A panic names its line and, for arithmetic, its class; the runtime's
    // `ProgramFailedToComplete` says neither.
    let panicked = panic(logs_slice);
    let class = class.or_else(|| panicked.as_ref()?.advice().1);
    // A name is only trustworthy alongside a number: that pair means a real
    // AnchorError line rather than a stray log.
    if anchor.number.is_some()
        && let Some(name) = &anchor.name
    {
        headline = name.clone();
    }
    if let Some(message) = &anchor.message
        && !message.is_empty()
    {
        meaning = message.clone();
    }

    // Code-specific advice wins; a class's help is the generic fallback.
    if let Some(advice) = Some(help).filter(|h| !h.is_empty()).or_else(|| class.map(Class::help)) {
        notes.push(Note::new(id.clone(), Tier::Help, advice.to_string()));
    }
    // Dropped by idl::enrich once the IDL names the code.
    if let Code::Custom(n) = code
        && let Some(index) = anchor::user_code(n)
        && errors::anchor_applies(program)
    {
        notes.push(Note::new(
            DiagnosticId::Log(LogId::AnchorUserRange),
            Tier::Note,
            format!("program-defined error #{index} — check the program's error enum"),
        ));
    }
    if let (Code::Custom(n), DiagnosticId::Program { .. }) = (&code, &id)
        && node.is_none()
        && anchor.number != Some(*n)
    {
        notes.push(Note::new(
            DiagnosticId::Log(LogId::NameUnnamed),
            Tier::Help,
            format!(
                "the error text does not say which program raised {n:#x} — read the transaction's logs \
                 (`error.logs`, or `await error.getLogs()`), or send it with skipPreflight and diagnose its signature"
            ),
        ));
    }
    // Superseded by the IDL's declared signer roles, when there are any.
    if let (Code::Named(name), Some(index)) = (&code, node)
        && name == "MissingRequiredSignature"
        && let Some(missing) = unsigned_accounts(&nodes[index])
    {
        notes.push(Note::new(
            DiagnosticId::Log(LogId::SignatureMissing),
            Tier::Note,
            format!("no signature from: {missing}"),
        ));
    }
    notes.extend(log_notes(&code, logs_slice, cu, cu_limit));
    notes.extend(anchor_notes(&id, &anchor));

    finalize(&mut notes);
    Some(Failure {
        instruction,
        node,
        code,
        id,
        headline,
        meaning,
        class,
        account: anchor.account,
        source: anchor.source.or_else(|| panicked?.source),
        notes,
    })
}

/// A runtime error by its variant name, whether it came as `IncorrectProgramId`
/// or as the text it prints, `incorrect program id for instruction`.
fn named(name: &str) -> Code {
    match errors::solana::runtime(name) {
        Some(_) => Code::Named(name.to_string()),
        None => Code::Named(errors::solana::variant(name).unwrap_or(name).to_string()),
    }
}

const RENT: &str = "InsufficientFundsForRent";

fn classify(err: &Value) -> Option<(Option<usize>, Code)> {
    if let Some(name) = err.as_str() {
        return Some((None, named(name)));
    }
    let (key, value) = err.as_object()?.iter().next()?;
    if key != "InstructionError" {
        let account = value["account_index"].as_u64().filter(|_| key == RENT);
        let code = account.map_or_else(|| Code::Named(key.clone()), |index| Code::Rent(index as usize));
        return Some((None, code));
    }
    let parts = value.as_array()?;
    let index = parts.first().and_then(Value::as_u64).map(|i| i as usize);
    let code = match parts.get(1) {
        Some(Value::String(name)) => named(name),
        Some(Value::Object(map)) => match map.iter().next() {
            Some((name, code)) if name == "Custom" => Code::Custom(code.as_u64().unwrap_or(0) as u32),
            Some((name, detail)) => Code::Other(format!("{name}: {detail}")),
            None => Code::Other("unknown".to_string()),
        },
        other => Code::Other(other.map(ToString::to_string).unwrap_or_default()),
    };
    Some((index, code))
}

/// Resolves a wire code into its identity, name, meaning, class, and advice.
fn describe(code: &Code, program: &str) -> (DiagnosticId, String, String, Option<Class>, &'static str) {
    let from = |id, known: Known| {
        (
            id,
            known.name.to_string(),
            known.message.to_string(),
            known.class,
            known.help,
        )
    };
    let unknown = |id, headline: String, meaning: &str| (id, headline, meaning.to_string(), None, "");
    match code {
        Code::Custom(n) => {
            let scoped = DiagnosticId::Program {
                program: program.to_string(),
                code: *n,
            };
            if let Some(known) = errors::solana::program(program, *n) {
                return from(scoped, known);
            }
            if !errors::anchor_applies(program) {
                return unknown(
                    scoped,
                    format!("custom program error {n}"),
                    "an entry in the program's own error enum",
                );
            }
            if let Some(index) = anchor::user_code(*n) {
                return unknown(
                    scoped,
                    format!("Anchor user error #{index}"),
                    "defined by the program itself; the IDL carries its name and message",
                );
            }
            match anchor::lookup(*n) {
                Some(known) => from(DiagnosticId::Anchor(*n), known),
                None => unknown(
                    scoped,
                    format!("custom program error {n}"),
                    "not a known Anchor or SPL code",
                ),
            }
        }
        Code::Named(name) => {
            let id = DiagnosticId::Runtime(name.clone());
            match errors::solana::runtime(name) {
                Some(known) => from(id, known),
                None => unknown(id, name.clone(), ""),
            }
        }
        Code::Rent(_) => describe(&Code::Named(RENT.to_string()), program),
        Code::Other(detail) => unknown(DiagnosticId::Other, detail.clone(), ""),
    }
}
