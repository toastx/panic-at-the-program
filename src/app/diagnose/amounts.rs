//! The amounts behind a failure, by name: what the accounts held, against what
//! the transaction asked for.

use std::cmp::Ordering;

use super::*;
use crate::app::errors::{Class, anchor};
use crate::app::idl::{self, Type};
use crate::app::solana::{self, Node, Tx, bs58_decode, u64_at};
use crate::ui::widgets::short;

/// A number and what it measures: an argument, or a token account's balance.
struct Amount {
    name: String,
    value: u64,
}

/// Adds the note that says which amounts were short, in place of any that says
/// it without names.
pub fn add_amounts(tx: &mut Tx) {
    let Some(note) = note(tx) else { return };
    let Some(failure) = &mut tx.failure else { return };
    failure.notes.retain(|old| old.id != note.id);
    failure.notes.push(note);
    finalize(&mut failure.notes);
}

fn note(tx: &Tx) -> Option<Note> {
    let failure = tx.failure.as_ref()?;
    let recorded = || tx.accounts.iter().all(|a| solana::shown(&tx.cluster, &a.key).is_some());
    // What a landed transaction's accounts hold now is not what it found.
    if !tx.accounts_complete || (tx.payer.is_some() && !recorded()) {
        return None;
    }
    match &failure.code {
        Code::Rent(account) => rent(tx, *account),
        Code::Named(name) if name == "InsufficientFundsForFee" => fee(tx),
        _ => instruction(tx, failure, &tx.nodes[failure.node?]),
    }
}

fn sol(lamports: u64) -> String {
    format!("{:.9} SOL", lamports as f64 / 1e9)
}

fn shortfall(text: String) -> Option<Note> {
    Some(Note::new(DiagnosticId::Log(LogId::LamportShortfall), Tier::Help, text))
}

/// What the fee payer held against the fee.
fn fee(tx: &Tx) -> Option<Note> {
    let payer = tx.accounts.first()?.key.clone();
    let held = solana::account_states(&tx.cluster, &[payer])
        .into_values()
        .next()?
        .lamports;
    let holds = format!("the fee payer holds {}", sol(held));
    // A payer that holds the fee we worked out was charged for something else.
    shortfall(match tx.fee_due.filter(|fee| *fee > held) {
        Some(fee) => format!("{holds} but the fee is {}, short by {}", sol(fee), sol(fee - held)),
        None => format!("{holds}, which does not cover the fee"),
    })
}

/// What the account left below its rent minimum held, and what it has to keep.
fn rent(tx: &Tx, index: usize) -> Option<Note> {
    let payer = &tx.accounts.first()?.key;
    let key = &tx.accounts.get(index)?.key;
    let states = solana::account_states(&tx.cluster, &[payer.clone(), key.clone()]);
    // The payer exists. Without it nothing was read, so a gap means nothing.
    states.get(payer)?;
    let (held, size) = states
        .get(key)
        .map_or((0, 0), |state| (state.lamports, state.data.len()));
    // Test runs have no RPC to ask once they are over.
    let offline = || (tx.cluster == crate::suite::CLUSTER).then_some((128 + size as u64) * 6960);
    let minimum = solana::rent_exempt_minimum(&tx.cluster, size).or_else(offline)?;
    let who = match index {
        0 => "the fee payer".to_string(),
        _ => format!("account #{index} ({})", short(key)),
    };
    shortfall(format!(
        "{who} held {} before, and must end with at least {}, the minimum for {size} bytes, or with nothing",
        sol(held),
        sol(minimum)
    ))
}

/// The failing instruction's `u64` arguments against its token accounts.
fn instruction(tx: &Tx, failure: &Failure, node: &Node) -> Option<Note> {
    let idl = idl::idl(&tx.cluster, &node.program)?;
    let data = bs58_decode(&node.data);
    let called = idl::instruction(&idl, &data)?;
    let args: Vec<Amount> = idl::argument_slots(&idl, &data)
        .into_iter()
        .filter(|slot| slot.ty == Type::U64)
        .map(|slot| Amount {
            name: slot.name,
            value: u64_at(&data, slot.offset),
        })
        .collect();
    let keys: Vec<String> = node.accounts.iter().map(|account| account.key.clone()).collect();
    let states = solana::account_states(&tx.cluster, &keys);
    let balances: Vec<Amount> = called
        .specs
        .into_iter()
        .zip(&keys)
        .filter_map(|(spec, key)| {
            let state = states.get(key)?;
            solana::is_token(&state.owner, &state.data).then(|| Amount {
                name: spec.name,
                value: u64_at(&state.data, 64),
            })
        })
        .collect();

    match (
        &failure.id,
        failure.class,
        anchor::log(&tx.logs[node.logs.clone()]).compared,
    ) {
        (id, _, Some((left, right))) if !is_equality(id) => {
            named_pair(&called.name, &args, &balances, left.parse().ok()?, right.parse().ok()?)
        }
        (DiagnosticId::Program { .. }, None | Some(Class::Insufficient), None) => list(&called.name, &args, &balances),
        _ => None,
    }
}

/// Names a logged pair when one balance and one argument fit it, one way round.
fn named_pair(call: &str, args: &[Amount], balances: &[Amount], left: u64, right: u64) -> Option<Note> {
    let mut fits = balances
        .iter()
        .flat_map(|held| args.iter().map(move |asked| (held, asked)))
        .filter(|(held, asked)| [(left, right), (right, left)].contains(&(held.value, asked.value)));
    let (Some((held, asked)), None) = (fits.next(), fits.next()) else {
        return None;
    };
    let (name, held, asked) = (&held.name, held.value, asked.value);
    let text = match held.cmp(&asked) {
        Ordering::Less => format!(
            "{name} holds {held} but {call} asks for {asked}, short by {}",
            asked - held
        ),
        Ordering::Greater => format!("{name} holds {held} and {call} asks for {asked}"),
        // Either number could be either side.
        Ordering::Equal => return None,
    };
    Some(Note::new(DiagnosticId::Log(LogId::ValueMismatch), Tier::Fix, text))
}

/// Every amount there is, for a program that rejected one without saying which.
fn list(call: &str, args: &[Amount], balances: &[Amount]) -> Option<Note> {
    if args.is_empty() || balances.is_empty() {
        return None;
    }
    // Among several arguments nothing says which to hold a balance against, and
    // no balance is below 0.
    let asked = match args {
        [only] => only.value,
        _ => 0,
    };
    let verdict = match balances.iter().filter(|held| held.value < asked).count() {
        1 => "  likely short",
        _ => "",
    };
    let asks = args.iter().map(|arg| (call, arg.name.as_str(), arg.value, ""));
    let holds = balances.iter().map(|held| {
        let verdict = if held.value < asked { verdict } else { "" };
        (held.name.as_str(), "balance", held.value, verdict)
    });
    let rows: Vec<_> = asks.chain(holds).collect();
    let whose = rows.iter().map(|row| row.0.len()).max()?;
    let what = rows.iter().map(|row| row.1.len()).max()?;
    let mut text = "the amounts before it ran".to_string();
    for (name, amount, value, verdict) in rows {
        text.push_str(&format!("\n{name:<whose$}   {amount:<what$} = {value}{verdict}"));
    }
    Some(Note::new(DiagnosticId::Log(LogId::AmountsBefore), Tier::Note, text))
}
