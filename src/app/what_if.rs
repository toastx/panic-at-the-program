//! Replays a recorded transaction with edited inputs. Accounts, flags,
//! arguments, clock and compute can change; the program binary never does.

use std::collections::{BTreeMap, HashMap};

use litesvm::LiteSVM;
use serde_json::{Value, json};
use solana_account::Account;
use solana_address::Address;
use solana_instruction::{AccountMeta, Instruction};
use solana_message::compiled_instruction::CompiledInstruction;
use solana_message::{Message, VersionedMessage};
use solana_transaction::versioned::VersionedTransaction;

use super::idl::{self, Slot, Type};
use super::solana::{self, Status, TOKEN, TOKEN_2022, Tx, base64_encode, bs58_decode, bs58_encode};

pub const CLOCK: Address = Address::from_str_const("SysvarC1ock11111111111111111111111111111111");
const COMPUTE_BUDGET: Address = Address::from_str_const("ComputeBudget111111111111111111111111111111");
const NATIVE_LOADER: Address = Address::from_str_const("NativeLoader1111111111111111111111111111111");
const SYSVARS: Address = Address::from_str_const("Sysvar1111111111111111111111111111111111111");
const SYSTEM: Address = Address::from_str_const(solana::SYSTEM);
/// Where a token account keeps its state byte, and the value that freezes it.
const TOKEN_STATE: usize = 108;
const FROZEN: u8 = 2;

pub type Accounts = HashMap<Address, Account>;

/// One transaction a test sent, with the accounts as they were before it ran.
#[derive(Clone)]
pub struct Replay {
    keys: Vec<Address>,
    instructions: Vec<Instruction>,
    accounts: Accounts,
}

/// Everything a test run recorded.
#[derive(Default)]
pub struct Recording {
    /// By the key each transaction opens under, in the order they were sent.
    pub replays: Vec<(String, Replay)>,
    /// Programs and their data: large, and the same for every transaction.
    pub programs: Accounts,
}

impl Recording {
    fn position(&self, key: &str) -> Option<usize> {
        self.replays.iter().position(|(known, _)| known == key)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    /// The accounts a transaction ran against, as `solana::show_accounts` takes them.
    pub fn accounts(&self, key: &str) -> Option<Value> {
        let (_, replay) = &self.replays[self.position(key)?];
        let found = |key| replay.accounts.get(key).or_else(|| self.programs.get(key));
        Some(accounts_json(replay.keys.iter().map(|key| (key, found(key)))))
    }

    pub fn lab(&self, cluster: &str, key: &str) -> Result<Lab, String> {
        let at = self.position(key).ok_or("not recorded")?;
        let (_, replay) = &self.replays[at];
        // An edit may name any account the run saw, as it was at the time: the
        // last to be inserted is the last one recorded before this transaction.
        let (earlier, later) = self.replays.split_at(at);
        let mut accounts = Accounts::new();
        for (_, seen) in later.iter().rev().chain(earlier) {
            accounts.extend(seen.accounts.clone());
        }
        // What this one found missing stays missing.
        accounts.retain(|key, _| !replay.keys.contains(key));
        accounts.extend(self.programs.clone());
        Lab::new(cluster, replay, &accounts)
    }
}

#[derive(Debug, PartialEq)]
enum Edit {
    Account(Address, Change),
    Address {
        from: Address,
        to: Address,
        copy: bool,
    },
    Flag(Address, Flag, bool),
    Argument {
        instruction: usize,
        offset: usize,
        bytes: Vec<u8>,
    },
    Compute(u32),
}

/// A change to one account's state.
#[derive(Debug, PartialEq)]
enum Change {
    Missing,
    Lamports(u64),
    Owner(Address),
    NotExecutable,
    /// Data, the Clock's included.
    Bytes(usize, Vec<u8>),
}

/// What an instruction asks of an account.
#[derive(Debug, PartialEq, Clone, Copy)]
enum Flag {
    Signer,
    Writable,
}

impl Change {
    fn apply(&self, account: &mut Account) -> Result<(), String> {
        match self {
            Change::Missing => *account = Account::default(),
            Change::Lamports(lamports) => account.lamports = *lamports,
            Change::Owner(owner) => account.owner = *owner,
            Change::NotExecutable => account.executable = false,
            Change::Bytes(offset, bytes) => return overwrite(&mut account.data, *offset, bytes),
        }
        Ok(())
    }
}

/// An edit that was tried. `rejected` says why the transaction failed.
pub struct Trial {
    pub text: String,
    pub rejected: Option<String>,
}

/// A recorded transaction loaded into a VM, ready to be edited and rerun.
pub struct Lab {
    svm: LiteSVM,
    cluster: String,
    replay: Replay,
    names: Vec<(String, Address)>,
    arguments: Vec<(usize, Slot)>,
}

/// An account as the RPC returns it.
pub fn account(value: &Value) -> Option<Account> {
    Some(Account {
        lamports: value["lamports"].as_u64()?,
        data: solana::base64_decode(value.pointer("/data/0")?.as_str()?),
        owner: value["owner"].as_str()?.parse().ok()?,
        executable: value["executable"].as_bool()?,
        rent_epoch: 0,
    })
}

fn account_json(account: &Account) -> Value {
    json!({
        "lamports": account.lamports,
        "owner": account.owner.to_string(),
        "executable": account.executable,
        "rentEpoch": account.rent_epoch,
        "data": [base64_encode(&account.data), "base64"],
    })
}

fn accounts_json<'a>(accounts: impl Iterator<Item = (&'a Address, Option<&'a Account>)>) -> Value {
    accounts
        .map(|(key, account)| (key.to_string(), account.map(account_json)))
        .collect()
}

impl Replay {
    /// None when the message does not carry every account it uses.
    pub fn new(message: &Value, accounts: Accounts) -> Option<Self> {
        let roles = solana::account_roles(&json!({"transaction": {"message": message}}));
        let keys: Vec<Address> = roles.iter().map(|role| role.key.parse().ok()).collect::<Option<_>>()?;
        let instructions = message["instructions"]
            .as_array()?
            .iter()
            .map(|entry| {
                let accounts = entry["accounts"].as_array()?.iter().map(|index| {
                    let index = index.as_u64()? as usize;
                    let role = roles.get(index)?;
                    Some(AccountMeta {
                        pubkey: keys[index],
                        is_signer: role.signer,
                        is_writable: role.writable,
                    })
                });
                Some(Instruction {
                    program_id: *keys.get(entry["programIdIndex"].as_u64()? as usize)?,
                    accounts: accounts.collect::<Option<_>>()?,
                    data: bs58_decode(entry["data"].as_str()?),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        (!keys.is_empty()).then_some(Replay {
            keys,
            instructions,
            accounts,
        })
    }

    /// Every use of an account by an instruction.
    fn uses(&self, key: Address) -> impl Iterator<Item = &AccountMeta> {
        let metas = self.instructions.iter().flat_map(|instruction| &instruction.accounts);
        metas.filter(move |meta| meta.pubkey == key)
    }
}

/// A stand-in address, the same every time for the same account and purpose.
fn derived(key: &Address, purpose: &str) -> Address {
    Address::new_from_array(idl::sha256(&[key.as_ref(), purpose.as_bytes()]))
}

fn address(value: &str) -> Result<Address, String> {
    value.parse().map_err(|_| format!("`{value}` is not an address"))
}

fn parsed<T: std::str::FromStr>(value: &str) -> Result<T, String> {
    value.parse().map_err(|_| format!("`{value}` does not fit here"))
}

/// `+1y`, `-30d`, `+1000`, or an absolute number.
fn shifted(current: i64, value: &str) -> Result<i64, String> {
    let (digits, unit) = match value.char_indices().last() {
        Some((at, 'm')) => (&value[..at], 60),
        Some((at, 'h')) => (&value[..at], 3_600),
        Some((at, 'd')) => (&value[..at], 86_400),
        Some((at, 'y')) => (&value[..at], 31_536_000),
        _ => (value, 1),
    };
    let start = if value.starts_with(['+', '-']) { current } else { 0 };
    parsed::<i64>(digits)?
        .checked_mul(unit)
        .and_then(|amount| start.checked_add(amount))
        .ok_or_else(|| format!("`{value}` is out of range"))
}

fn encode(ty: &Type, value: &str) -> Result<Vec<u8>, String> {
    let (width, signed) = match ty {
        Type::Bool => return Ok(vec![u8::from(parsed::<bool>(value)?)]),
        Type::Pubkey => return Ok(address(value)?.to_bytes().to_vec()),
        Type::U8 => (1, false),
        Type::U16 => (2, false),
        Type::U32 => (4, false),
        Type::U64 => (8, false),
        Type::U128 => (16, false),
        Type::I8 => (1, true),
        Type::I16 => (2, true),
        Type::I32 => (4, true),
        Type::I64 => (8, true),
        Type::I128 => (16, true),
        _ => return Err("only numbers, bools and addresses have names; use data[offset] = 0x..".to_string()),
    };
    let spare = 128 - width * 8;
    let bytes = if signed {
        let max = i128::MAX >> spare;
        let number = if value == "max" { max } else { parsed(value)? };
        (-max - 1..=max).contains(&number).then(|| number.to_le_bytes())
    } else {
        let max = u128::MAX >> spare;
        let number = if value == "max" { max } else { parsed(value)? };
        (number <= max).then(|| number.to_le_bytes())
    };
    let bytes = bytes.ok_or_else(|| format!("`{value}` is out of range"))?;
    Ok(bytes[..width].to_vec())
}

fn hex(value: &str) -> Result<Vec<u8>, String> {
    let error = || format!("`{value}` is not hex bytes like 0xff00");
    let digits = value.strip_prefix("0x").filter(|d| d.is_ascii()).ok_or_else(error)?;
    if digits.is_empty() || digits.len() % 2 != 0 {
        return Err(error());
    }
    (0..digits.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&digits[at..at + 2], 16).map_err(|_| error()))
        .collect()
}

fn overwrite(data: &mut [u8], offset: usize, bytes: &[u8]) -> Result<(), String> {
    let size = data.len();
    offset
        .checked_add(bytes.len())
        .and_then(|end| data.get_mut(offset..end))
        .ok_or_else(|| format!("no byte {offset}: it holds {size}"))?
        .copy_from_slice(bytes);
    Ok(())
}

/// A token account, not a mint or a multisig. Past the plain size, Token-2022
/// says which it is after the base layout.
pub fn is_token(account: &Account) -> bool {
    const MULTISIG: usize = 355;
    [TOKEN, TOKEN_2022].contains(&account.owner.to_string().as_str())
        && match account.data.len() {
            165 => true,
            MULTISIG => false,
            _ => account.data.get(165) == Some(&2),
        }
}

impl Lab {
    /// `others` are programs, and accounts an edit may bring in.
    pub fn new(cluster: &str, replay: &Replay, others: &Accounts) -> Result<Self, String> {
        let mut svm = LiteSVM::new()
            .with_sigverify(false)
            .with_blockhash_check(false)
            .with_log_bytes_limit(None);
        let mut accounts = others.clone();
        accounts.extend(replay.accounts.clone());
        accounts.retain(|_, account| account.owner != NATIVE_LOADER);
        // A program is compiled when it is set, from data that must be there
        // already, and is hidden in the slot before. Nothing is before slot 0.
        let mut genesis = svm.get_account(&CLOCK).unwrap_or_default();
        let clock = accounts.remove(&CLOCK).unwrap_or_else(|| genesis.clone());
        genesis.data[..8].fill(0);
        let mut accounts: Vec<_> = accounts.into_iter().collect();
        accounts.sort_by_key(|(_, account)| account.executable);
        for (key, account) in [(CLOCK, genesis)].into_iter().chain(accounts).chain([(CLOCK, clock)]) {
            svm.set_account(key, account).map_err(|err| format!("{key}: {err}"))?;
        }

        let mut names: Vec<(String, Address)> = Vec::new();
        let mut arguments: Vec<(usize, Slot)> = Vec::new();
        for (index, instruction) in replay.instructions.iter().enumerate() {
            let Some(idl) = idl::idl(cluster, &instruction.program_id.to_string()) else {
                continue;
            };
            let specs = idl::instruction(&idl, &instruction.data).map_or_else(Vec::new, |decoded| decoded.specs);
            for (spec, meta) in specs.into_iter().zip(&instruction.accounts) {
                // The first use of a name keeps it; `#n` still reaches the rest.
                if spec.name != "args" && !names.iter().any(|(name, _)| *name == spec.name) {
                    names.push((spec.name, meta.pubkey));
                }
            }
            for mut slot in idl::argument_slots(&idl, &instruction.data) {
                // Numbered like the instructions on the Execution screen.
                if arguments.iter().any(|(_, seen)| seen.name == slot.name) {
                    slot.name = format!("{}.{}", index + 1, slot.name);
                }
                arguments.push((index, slot));
            }
        }
        for (index, key) in replay.keys.iter().enumerate() {
            if !names.iter().any(|(_, named)| named == key) {
                names.push((format!("#{index}"), *key));
            }
        }
        Ok(Lab {
            svm,
            cluster: cluster.to_string(),
            replay: replay.clone(),
            names,
            arguments,
        })
    }

    fn key(&self, name: &str) -> Result<Address, String> {
        let numbered = || self.replay.keys.get(name.strip_prefix('#')?.parse::<usize>().ok()?);
        self.names
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, key)| key)
            .or_else(numbered)
            .copied()
            .ok_or_else(|| {
                let known: Vec<&str> = self.names.iter().map(|(name, _)| name.as_str()).collect();
                format!("no account `{name}`; there is {}", known.join(", "))
            })
    }

    /// The named fields of an account's data.
    fn slots(&self, key: &Address) -> Vec<Slot> {
        let Some(account) = self.svm.get_account(key) else {
            return Vec::new();
        };
        if is_token(&account) {
            let slot = |name: &str, offset, ty| Slot {
                name: name.to_string(),
                offset,
                ty,
            };
            return vec![
                slot("mint", 0, Type::Pubkey),
                slot("owner", 32, Type::Pubkey),
                slot("amount", 64, Type::U64),
            ];
        }
        idl::idl(&self.cluster, &account.owner.to_string())
            .map_or_else(Vec::new, |idl| idl::account_slots(&idl, &account.data))
    }

    fn parse(&self, text: &str) -> Result<Vec<Edit>, String> {
        text.split(',').map(|part| self.edit(part.trim())).collect()
    }

    fn edit(&self, text: &str) -> Result<Edit, String> {
        let (path, value) = text
            .split_once('=')
            .map(|(path, value)| (path.trim(), value.trim()))
            .ok_or_else(|| format!("`{text}` is not `name = value`"))?;
        let (head, rest) = path.split_once('.').unwrap_or((path, ""));
        match (head, rest) {
            // First, for an account named like one of the others.
            (_, "") if ["missing", "frozen"].contains(&value) => self.account_edit(self.key(head)?, rest, value),
            ("compute", "") => Ok(Edit::Compute(parsed(value)?)),
            ("slot", "") => self.clock(0, value),
            ("epoch", "") => self.clock(16, value),
            ("clock", "") => self.clock(32, value),
            ("args", name) => {
                let (instruction, slot) = self
                    .arguments
                    .iter()
                    .find(|(_, slot)| slot.name == name)
                    .ok_or_else(|| format!("no argument `{name}`"))?;
                Ok(Edit::Argument {
                    instruction: *instruction,
                    offset: slot.offset,
                    bytes: encode(&slot.ty, value)?,
                })
            }
            _ => self.account_edit(self.key(head)?, rest, value),
        }
    }

    fn clock(&self, offset: usize, value: &str) -> Result<Edit, String> {
        let data = self.svm.get_account(&CLOCK).unwrap_or_default().data;
        let moved = shifted(solana::u64_at(&data, offset) as i64, value)?;
        // Only the time itself has a before zero.
        if moved < 0 && offset != 32 {
            return Err(format!("`{value}` is before the first one"));
        }
        Ok(Edit::Account(
            CLOCK,
            Change::Bytes(offset, moved.to_le_bytes().to_vec()),
        ))
    }

    fn account_edit(&self, key: Address, field: &str, value: &str) -> Result<Edit, String> {
        let account = self.svm.get_account(&key).unwrap_or_default();
        let used = key == self.replay.keys[0] || self.replay.uses(key).next().is_some();
        let change = match (field, value) {
            ("signer" | "writable" | "address", _) if !used => {
                return Err("no instruction takes it as an account".to_string());
            }
            ("signer", _) => return Ok(Edit::Flag(key, Flag::Signer, parsed(value)?)),
            ("writable", _) => return Ok(Edit::Flag(key, Flag::Writable, parsed(value)?)),
            ("address", _) => {
                let copy = value == "copy";
                let to = if copy { derived(&key, "copy") } else { address(value)? };
                if !copy && self.svm.get_account(&to).is_none() && !self.replay.keys.contains(&to) {
                    return Err(format!("no recorded transaction used {to}, so its state is unknown"));
                }
                return Ok(Edit::Address { from: key, to, copy });
            }
            ("", "missing") => Change::Missing,
            ("", "frozen") if is_token(&account) => Change::Bytes(TOKEN_STATE, vec![FROZEN]),
            ("", "frozen") => return Err("only a token account can be frozen".to_string()),
            ("lamports", "below-rent") => {
                Change::Lamports(self.svm.minimum_balance_for_rent_exemption(account.data.len()) - 1)
            }
            ("lamports", _) => Change::Lamports(parsed(value)?),
            ("owner", "other") => Change::Owner(derived(&key, "owner")),
            ("owner", _) => Change::Owner(address(value)?),
            // Making one executable would take a program to put in it.
            ("executable", "false") => Change::NotExecutable,
            _ => self.data_change(&key, field, value)?,
        };
        Ok(Edit::Account(key, change))
    }

    /// `data.<field> = value`, or `data[offset] = 0x..` where nothing names it.
    fn data_change(&self, key: &Address, field: &str, value: &str) -> Result<Change, String> {
        if let Some(offset) = field.strip_prefix("data[").and_then(|rest| rest.strip_suffix(']')) {
            return Ok(Change::Bytes(parsed(offset)?, hex(value)?));
        }
        let slot = field
            .strip_prefix("data.")
            .and_then(|name| self.slots(key).into_iter().find(|slot| slot.name == name))
            .ok_or_else(|| format!("can't set `{field}` to `{value}`"))?;
        Ok(Change::Bytes(slot.offset, encode(&slot.ty, value)?))
    }

    /// Runs the edited transaction: a `getTransaction` response, with the
    /// accounts it started from beside it.
    fn run(&self, edits: &[Edit]) -> Result<Value, String> {
        let mut svm = self.svm.clone();
        let mut instructions = self.replay.instructions.clone();
        let mut payer = self.replay.keys[0];
        // Set together at the end: until it has lamports, the VM drops an account.
        let mut accounts = BTreeMap::new();
        let mut moved = HashMap::new();
        let current = |key: &Address| self.svm.get_account(key).unwrap_or_default();

        for edit in edits {
            match edit {
                Edit::Account(key, change) => {
                    change.apply(accounts.entry(*key).or_insert_with(|| current(key)))?;
                }
                Edit::Address { from, to, .. } => {
                    moved.insert(*from, *to);
                }
                Edit::Flag(key, flag, on) => {
                    let metas = instructions.iter_mut().flat_map(|ix| &mut ix.accounts);
                    metas.filter(|meta| meta.pubkey == *key).for_each(|meta| match flag {
                        Flag::Signer => meta.is_signer = *on,
                        Flag::Writable => meta.is_writable = *on,
                    });
                    // The fee payer always signs and is writable, so losing
                    // either takes someone else to pay.
                    if *key == payer && !on {
                        payer = derived(key, "payer");
                        let funds = Account {
                            lamports: 1_000_000_000,
                            ..Account::default()
                        };
                        accounts.insert(payer, funds);
                    }
                }
                Edit::Argument {
                    instruction,
                    offset,
                    bytes,
                } => overwrite(&mut instructions[*instruction].data, *offset, bytes)?,
                Edit::Compute(limit) => {
                    let mut data = vec![2];
                    data.extend(limit.to_le_bytes());
                    let existing = instructions
                        .iter_mut()
                        .find(|ix| ix.program_id == COMPUTE_BUDGET && ix.data.first() == Some(&2));
                    match existing {
                        Some(instruction) => instruction.data = data,
                        // Last, so the other instructions keep their index.
                        None => instructions.push(Instruction {
                            program_id: COMPUTE_BUDGET,
                            accounts: Vec::new(),
                            data,
                        }),
                    }
                }
            }
        }

        // After the rest, so a copy carries the other edits, and all at once,
        // so two accounts can swap.
        for edit in edits {
            if let Edit::Address { from, to, copy: true } = edit {
                let original = accounts.get(from).cloned().unwrap_or_else(|| current(from));
                accounts.insert(*to, original);
            }
        }
        let metas = instructions.iter_mut().flat_map(|ix| &mut ix.accounts);
        for key in metas.map(|meta| &mut meta.pubkey).chain([&mut payer]) {
            *key = *moved.get(key).unwrap_or(key);
        }
        for (key, account) in accounts {
            svm.set_account(key, account).map_err(|err| err.to_string())?;
        }

        let message = Message::new(&instructions, Some(&payer));
        let message_json = message_json(&message);
        let keys = message.account_keys.clone();
        let read = |svm: &LiteSVM| -> Vec<_> { keys.iter().map(|key| svm.get_account(key)).collect() };
        let before = read(&svm);
        let transaction = VersionedTransaction {
            signatures: vec![Default::default(); message.header.num_required_signatures.into()],
            message: VersionedMessage::Legacy(message),
        };
        let (err, meta) = match svm.send_transaction(transaction) {
            Ok(meta) => (Value::Null, meta),
            Err(failed) => (json!(failed.err), failed.meta),
        };
        let after = read(&svm);
        let lamports = |accounts: &[Option<Account>]| -> Vec<u64> {
            let each = accounts.iter().map(Option::as_ref);
            each.map(|account| account.map_or(0, |account| account.lamports))
                .collect()
        };
        let inner: Vec<Value> = meta
            .inner_instructions
            .iter()
            .enumerate()
            .map(|(index, calls)| {
                let calls: Vec<Value> = calls.iter().map(|call| instruction_json(&call.instruction)).collect();
                json!({"index": index, "instructions": calls})
            })
            .collect();
        let meta = json!({
            "err": err,
            "logMessages": meta.logs,
            "computeUnitsConsumed": meta.compute_units_consumed,
            "fee": meta.fee,
            "innerInstructions": inner,
            "preBalances": lamports(&before),
            "postBalances": lamports(&after),
            "preTokenBalances": self.token_balances(&before),
            "postTokenBalances": self.token_balances(&after),
        });
        Ok(json!({
            "result": {"slot": 0, "transaction": {"message": message_json}, "meta": meta},
            "patp": {"accounts": accounts_json(keys.iter().zip(before.iter().map(Option::as_ref)))},
        }))
    }

    fn token_balances(&self, accounts: &[Option<Account>]) -> Vec<Value> {
        let tokens = accounts.iter().enumerate().filter_map(|(index, account)| {
            let data = &account.as_ref().filter(|account| is_token(account))?.data;
            let mint = Address::new_from_array(data[..32].try_into().ok()?);
            // ponytail: a mint no transaction named reads as raw units, which
            // the tap avoids by fetching it.
            let decimals = self.svm.get_account(&mint).and_then(|mint| mint.data.get(44).copied());
            let scale = 10f64.powi(decimals.unwrap_or(0).into());
            Some(json!({
                "accountIndex": index,
                "mint": mint.to_string(),
                "uiTokenAmount": {"uiAmount": solana::u64_at(data, 64) as f64 / scale},
            }))
        });
        tokens.collect()
    }

    /// Runs `text` and leaves the result where `solana::fetch` finds it, under
    /// the key it returns.
    pub fn open(&self, text: &str) -> Result<Tx, String> {
        let edits = if text.is_empty() { Vec::new() } else { self.parse(text)? };
        let value = self.run(&edits)?;
        let key = format!("what if {text}");
        solana::remember(&self.cluster, &key, value.clone());
        // Diagnosed against its own accounts, which are not the open ones.
        let accounts = value["patp"]["accounts"].clone();
        let open = solana::show_accounts((self.cluster.clone(), accounts));
        let tx = crate::ai::analyze(&key, &self.cluster, &value);
        solana::show_accounts(open);
        Ok(tx)
    }

    /// Err when the edit itself makes no sense, so nothing ran.
    pub fn attempt(&self, text: String) -> Result<Trial, String> {
        let tx = self.open(&text)?;
        let rejected = (tx.status == Status::Failed).then(|| reason(&tx));
        Ok(Trial { text, rejected })
    }

    /// The edge cases worth trying on any transaction, as edit text.
    pub fn sweep(&self) -> Vec<String> {
        let mut cases = Vec::new();
        for key in &self.replay.keys {
            let name = self.names.iter().find(|(_, named)| named == key);
            let (Some((name, _)), Some(account)) = (name, self.svm.get_account(key)) else {
                continue;
            };
            if account.executable || [NATIVE_LOADER, SYSVARS].contains(&account.owner) {
                continue;
            }
            let metas = || self.replay.uses(*key);
            if metas().next().is_none() {
                continue;
            }
            // Paying the fee makes an account writable whatever the program wants.
            let pays = *key == self.replay.keys[0];
            let writable = !pays && metas().any(|meta| meta.is_writable);
            let mut add = |applies: bool, edit: &str| {
                if applies {
                    cases.push(format!("{name}{edit}"));
                }
            };
            // And without it there is no transaction.
            add(!pays, " = missing");
            add(account.owner != SYSTEM, ".owner = other");
            add(true, ".address = copy");
            add(metas().any(|meta| meta.is_signer), ".signer = false");
            add(writable, ".writable = false");
            add(writable && account.owner != SYSTEM, ".lamports = below-rent");
            add(is_token(&account), ".data.amount = 0");
            add(is_token(&account), " = frozen");
            for slot in self.slots(key).iter().filter(|slot| slot.ty == Type::Bool) {
                let flipped = account.data[slot.offset] == 0;
                add(true, &format!(".data.{} = {flipped}", slot.name));
            }
        }
        for (_, slot) in &self.arguments {
            // Only numbers have a max.
            if encode(&slot.ty, "max").is_ok() {
                cases.extend(["0", "max"].map(|value| format!("args.{} = {value}", slot.name)));
            }
        }
        cases.extend(["clock = +1y", "clock = -1y"].map(str::to_string));
        cases.retain(|text| {
            self.parse(text)
                .is_ok_and(|edits| edits.iter().any(|edit| self.changes(edit)))
        });
        cases
    }

    /// False for an edit that writes what is already there.
    fn changes(&self, edit: &Edit) -> bool {
        let differs = |data: &[u8], offset: usize, bytes: &[u8]| data.get(offset..offset + bytes.len()) != Some(bytes);
        match edit {
            Edit::Account(key, Change::Bytes(offset, bytes)) => {
                differs(&self.svm.get_account(key).unwrap_or_default().data, *offset, bytes)
            }
            Edit::Argument {
                instruction,
                offset,
                bytes,
            } => differs(&self.replay.instructions[*instruction].data, *offset, bytes),
            _ => true,
        }
    }
}

/// Why a transaction failed, in a few words.
pub fn reason(tx: &Tx) -> String {
    match (&tx.failure, &tx.error) {
        (Some(failure), _) => failure.headline.clone(),
        (None, Some(error)) => error.clone(),
        (None, None) => String::new(),
    }
}

fn instruction_json(instruction: &CompiledInstruction) -> Value {
    json!({
        "programIdIndex": instruction.program_id_index,
        "accounts": instruction.accounts,
        "data": bs58_encode(&instruction.data),
    })
}

fn message_json(message: &Message) -> Value {
    let keys: Vec<String> = message.account_keys.iter().map(Address::to_string).collect();
    let instructions: Vec<Value> = message.instructions.iter().map(instruction_json).collect();
    json!({
        "accountKeys": keys,
        "instructions": instructions,
        "header": {
            "numRequiredSignatures": message.header.num_required_signatures,
            "numReadonlySignedAccounts": message.header.num_readonly_signed_accounts,
            "numReadonlyUnsignedAccounts": message.header.num_readonly_unsigned_accounts,
        },
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const AMOUNT: u64 = 40;

    /// A token transfer of 40 out of 100. `#0` pays, owns and signs, `#1` is
    /// the source, `#2` the destination, `#3` the Token program.
    pub(crate) fn transfer() -> Replay {
        let key = |n: u8| Address::new_from_array([n; 32]);
        let token: Address = TOKEN.parse().unwrap();
        let held = |amount: u64| {
            let mut data = vec![0; 165];
            data[..32].copy_from_slice(key(9).as_ref());
            data[32..64].copy_from_slice(key(1).as_ref());
            data[64..72].copy_from_slice(&amount.to_le_bytes());
            data[TOKEN_STATE] = 1;
            Account {
                lamports: 2_039_280,
                data,
                owner: token,
                ..Account::default()
            }
        };
        let wallet = Account {
            lamports: 1_000_000_000,
            ..Account::default()
        };
        let mut data = vec![3];
        data.extend(AMOUNT.to_le_bytes());
        let message = json!({
            "accountKeys": [key(1).to_string(), key(2).to_string(), key(3).to_string(), TOKEN],
            "header": {
                "numRequiredSignatures": 1,
                "numReadonlySignedAccounts": 0,
                "numReadonlyUnsignedAccounts": 1,
            },
            "instructions": [{"programIdIndex": 3, "accounts": [1, 2, 0], "data": bs58_encode(&data)}],
        });
        let accounts = HashMap::from([(key(1), wallet), (key(2), held(100)), (key(3), held(0))]);
        Replay::new(&message, accounts).expect("a whole message")
    }

    fn lab() -> Lab {
        Lab::new("what-if-tests", &transfer(), &Accounts::new()).expect("loads")
    }

    fn outcome(lab: &Lab, text: &str) -> String {
        match lab.open(text) {
            Ok(tx) if tx.status == Status::Ok => "ok".to_string(),
            Ok(tx) => tx.error.unwrap_or_default(),
            Err(err) => format!("not run: {err}"),
        }
    }

    #[test]
    fn each_edit_reaches_the_program() {
        let lab = lab();
        for (text, expected) in [
            ("", "ok"),
            ("#1 = missing", "invalid account data for instruction"),
            ("#1 = frozen", "custom program error: 0x11"),
            ("#1.data.amount = 39", "custom program error: 0x1"),
            ("#1.data.amount = 40", "ok"),
            ("#1.data[64] = 0x2700000000000000", "custom program error: 0x1"),
            ("#1.owner = other", "modified data of an account it does not own"),
            ("#1.address = copy", "ok"),
            ("#1.data.amount = 0, #1.address = copy", "custom program error: 0x1"),
            ("#1.address = copy, #1.data.amount = 0", "custom program error: 0x1"),
            // Someone else signs and pays: the program sees the wrong owner.
            ("#0.address = copy", "custom program error: 0x4"),
            // Someone else pays, so the missing signature is the program's to catch.
            ("#0.signer = false", "missing required signature for instruction"),
            ("#1.lamports = 0", "invalid account data for instruction"),
            ("clock = +1y, slot = +10, epoch = 900", "ok"),
        ] {
            let got = outcome(&lab, text);
            assert!(got.contains(expected), "`{text}`: expected `{expected}`, got `{got}`");
        }
        assert_ne!(outcome(&lab, "#1.writable = false"), "ok");
        assert_ne!(outcome(&lab, "compute = 10"), "ok");
    }

    #[test]
    fn edits_that_make_no_sense_say_why() {
        let lab = lab();
        for (text, expected) in [
            ("nonsense", "is not `name = value`"),
            ("vault.lamports = 1", "no account `vault`"),
            ("#1.data.amount = -1", "does not fit"),
            ("#1.data[164] = 0xffff", "it holds 165"),
            ("#1.data[0] = 0xf", "not hex"),
            ("#1.data[0] = 0x\u{e9}", "not hex"),
            ("#1.data.nope = 1", "can't set"),
            ("#1.owner = me", "not an address"),
            ("args.amount = 1", "no argument"),
            ("clock = +9999999999999y", "out of range"),
            ("clock = \u{e9}", "does not fit"),
        ] {
            let got = outcome(&lab, text);
            assert!(got.contains(expected), "`{text}`: expected `{expected}`, got `{got}`");
        }
    }

    #[test]
    fn numbers_are_checked_against_their_type() {
        assert_eq!(encode(&Type::U8, "max"), Ok(vec![255]));
        assert_eq!(encode(&Type::I16, "max"), Ok(vec![255, 127]));
        assert_eq!(encode(&Type::I16, "-32768"), Ok(vec![0, 128]));
        assert_eq!(encode(&Type::U128, "max"), Ok(vec![255; 16]));
        assert!(encode(&Type::U8, "256").is_err());
        assert!(encode(&Type::I8, "-129").is_err());
        assert!(encode(&Type::Str, "max").is_err());
    }

    #[test]
    fn the_clock_moves_from_where_it_was() {
        let lab = lab();
        let read = |edit: &str| match lab.edit(edit) {
            Ok(Edit::Account(_, Change::Bytes(_, bytes))) => i64::from_le_bytes(bytes.try_into().unwrap()),
            other => panic!("{other:?}"),
        };
        assert_eq!(read("clock = +1d") - read("clock = +0"), 86_400);
        assert_eq!(read("clock = 1700000000"), 1_700_000_000);
    }

    #[test]
    fn a_result_shows_the_state_it_ran_with() {
        let lab = lab();
        let tx = lab.open("#1.data.amount = 7").unwrap();
        let value = solana::fetch("what-if-tests", &tx.signature).expect("opens like any other");
        let source = account(&value["patp"]["accounts"][key(2).to_string()]).unwrap();
        assert_eq!(solana::u64_at(&source.data, 64), 7);
        assert_eq!(tx.fee, 5000);
        assert_eq!(tx.payer.as_ref().map(|(_, lamports)| *lamports), Some(1_000_000_000));
    }

    #[test]
    fn the_sweep_only_proposes_edits_that_change_something() {
        let lab = lab();
        let sweep = lab.sweep();
        for expected in ["#1 = missing", "#1 = frozen", "#0.signer = false", "clock = +1y"] {
            assert!(sweep.iter().any(|text| text == expected), "{expected} in {sweep:?}");
        }
        let absent = [
            "#0 = missing",
            "#0.writable = false",
            "#2.data.amount = 0",
            "#3 = missing",
        ];
        assert!(!sweep.iter().any(|text| absent.contains(&text.as_str())), "{sweep:?}");
        let trials: Vec<Trial> = sweep.into_iter().map(|text| lab.attempt(text).unwrap()).collect();
        assert!(trials.iter().any(|trial| trial.rejected.is_none()));
        assert!(trials.iter().any(|trial| trial.rejected.is_some()));
    }

    fn key(n: u8) -> Address {
        Address::new_from_array([n; 32])
    }

    /// The transfer, on a validator at `slot` that has the Token program.
    fn at_slot(slot: u64) -> (Replay, Accounts) {
        let mut replay = transfer();
        let mut data = vec![0; 40];
        data[..8].copy_from_slice(&slot.to_le_bytes());
        let clock = Account {
            lamports: 1,
            data,
            owner: SYSVARS,
            ..Account::default()
        };
        replay.accounts.insert(CLOCK, clock);
        let token: Address = TOKEN.parse().unwrap();
        let program = LiteSVM::new().get_account(&token).unwrap();
        (replay, HashMap::from([(token, program)]))
    }

    /// The transfer, with an IDL that names its accounts and argument.
    fn named(cluster: &str, accounts: Value, replay: &Replay) -> Lab {
        let idl = json!({"instructions": [{
            "name": "transfer",
            "discriminant": {"value": 3},
            "accounts": accounts,
            "args": [{"name": "amount", "type": "u64"}],
        }]});
        solana::remember(cluster, &format!("idl-{TOKEN}"), idl);
        Lab::new(cluster, replay, &Accounts::new()).unwrap()
    }

    #[test]
    fn a_swap_exchanges_two_accounts() {
        let swap = format!("#1.address = {}, #2.address = {}", key(3), key(2));
        // The source is now the account that holds nothing.
        assert!(outcome(&lab(), &swap).contains("0x1"));
    }

    #[test]
    fn nested_accounts_keep_their_own_names() {
        let nested = json!([{"name": "tokens", "accounts": [{"name": "from"}, {"name": "to"}]}, {"name": "authority"}]);
        let lab = named("what-if-nested", nested, &transfer());
        for (name, n) in [("from", 2), ("to", 3), ("authority", 1)] {
            assert_eq!(lab.key(name), Ok(key(n)), "{name}");
        }
    }

    #[test]
    fn every_name_in_the_idl_can_be_edited() {
        let accounts = json!([{"name": "epoch"}, {"name": "to"}, {"name": "authority"}]);
        // Sent twice, the second time from an account to itself.
        let mut replay = transfer();
        let mut again = replay.instructions[0].clone();
        again.accounts[1] = again.accounts[0].clone();
        replay.instructions.push(again);
        let lab = named("what-if-names", accounts.clone(), &replay);
        assert_eq!(outcome(&lab, ""), "ok");
        assert_ne!(outcome(&lab, "epoch = missing"), "ok");
        assert_eq!(outcome(&lab, "args.amount = 60"), "ok");
        assert_eq!(outcome(&lab, "args.2.amount = 60"), "ok");
        assert!(outcome(&lab, "args.2.amount = 61").contains("0x1"));

        replay.instructions.remove(0);
        let lab = named("what-if-names", accounts, &replay);
        assert_eq!(outcome(&lab, "to.data.amount = 40"), "ok");
        let sweep = lab.sweep();
        assert!(
            !sweep.iter().any(|text| text.starts_with("to")),
            "once is enough: {sweep:?}"
        );
    }

    #[test]
    fn an_edit_must_fit_the_account_it_changes() {
        let token_2022: Address = TOKEN_2022.parse().unwrap();
        let mut replay = transfer();
        // A mint with a close authority, as long as a token account.
        let mut data = vec![0; 202];
        (data[45], data[165], data[166], data[168]) = (1, 1, 3, 32);
        let mint = Account {
            lamports: 5_000_000,
            data,
            owner: token_2022,
            ..Account::default()
        };
        replay.accounts.insert(key(3), mint);
        replay.accounts.get_mut(&key(1)).unwrap().data = vec![0; 200];
        let lab = Lab::new("what-if-tests", &replay, &Accounts::new()).unwrap();
        for text in [
            "#0 = frozen",
            "#2 = frozen",
            "#2.data.amount = 0",
            "#1.executable = true",
            // The program itself: no instruction takes it as an account.
            "#3.address = copy",
            "#3.signer = true",
        ] {
            assert!(
                outcome(&lab, text).contains("not run"),
                "{text}: {}",
                outcome(&lab, text)
            );
        }
        assert!(
            !lab.sweep()
                .iter()
                .any(|text| text.starts_with("#2") && text.contains("amount"))
        );
    }

    #[test]
    fn a_program_runs_at_any_slot() {
        let (replay, programs) = at_slot(1_000);
        let lab = Lab::new("what-if-tests", &replay, &programs).unwrap();
        for text in ["", "slot = -1", "slot = 0", "slot = 999", "slot = +1", "slot = -1000"] {
            assert_eq!(outcome(&lab, text), "ok", "`{text}`");
        }
        for text in ["slot = -1001", "epoch = -1"] {
            assert!(outcome(&lab, text).contains("not run"), "`{text}`");
        }
    }

    #[test]
    fn an_edit_can_use_any_account_the_run_saw() {
        let holding = |amount: u64| {
            let mut replay = transfer();
            let mut account = replay.accounts[&key(2)].clone();
            account.data[64..72].copy_from_slice(&amount.to_le_bytes());
            replay.keys.push(key(5));
            replay.accounts.insert(key(5), account);
            replay
        };
        let mut nothing_yet = transfer();
        nothing_yet.accounts.remove(&key(3));
        let sent = [("before", holding(50)), ("this", nothing_yet), ("after", holding(10))];
        let recording = Recording {
            replays: sent.map(|(key, replay)| (key.to_string(), replay)).into(),
            ..Recording::default()
        };
        let lab = recording.lab("what-if-tests", "this").unwrap();
        assert_ne!(outcome(&lab, ""), "ok", "#2 is only created later");
        let both = format!("#1.address = {}, #2.address = {}", key(5), key(2));
        assert_eq!(outcome(&lab, &both), "ok", "it held 50 at the time, not 10");
        assert!(outcome(&lab, &format!("#1.address = {}", key(6))).contains("state is unknown"));
    }

    #[test]
    fn precompiles_run() {
        let program = "Ed25519SigVerify111111111111111111111111111";
        let message = json!({
            "accountKeys": [key(1).to_string(), program],
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 1},
            // No signatures to check, which is valid.
            "instructions": [{"programIdIndex": 1, "accounts": [], "data": bs58_encode(&[0, 0])}],
        });
        let replay = Replay::new(&message, transfer().accounts).unwrap();
        let lab = Lab::new("what-if-tests", &replay, &Accounts::new()).unwrap();
        assert_eq!(outcome(&lab, ""), "ok");
    }

    #[test]
    fn edits_to_a_missing_account_add_up_in_any_order() {
        let mut replay = transfer();
        replay.accounts.remove(&key(3));
        let lab = Lab::new("what-if-tests", &replay, &Accounts::new()).unwrap();
        for text in ["#2.owner = other, #2.lamports = 9", "#2.lamports = 9, #2.owner = other"] {
            let value = lab.run(&lab.parse(text).unwrap()).unwrap();
            let account = account(&value["patp"]["accounts"][key(3).to_string()]).unwrap();
            assert_eq!(
                (account.lamports, account.owner),
                (9, derived(&key(3), "owner")),
                "`{text}`"
            );
        }
    }

    #[test]
    fn a_result_shows_what_moved() {
        let moved = |text: &str| -> Vec<(String, f64, f64)> {
            let tx = lab().open(text).unwrap();
            tx.balances.into_iter().map(|b| (b.key, b.before, b.after)).collect()
        };
        let fee = (key(1).to_string(), 1.0, 0.999_995);
        let tokens = [(key(2).to_string(), 100.0, 60.0), (key(3).to_string(), 0.0, 40.0)];
        assert_eq!(moved(""), [vec![fee.clone()], tokens.to_vec()].concat());
        assert_eq!(moved("#1.data.amount = 1"), [fee], "a failure still pays");
        assert!(moved("#0.lamports = 1").is_empty(), "unless it could not");
    }

    /// `cargo test --release what_if -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn time_a_sweep() {
        let start = std::time::Instant::now();
        let lab = lab();
        let loaded = start.elapsed();
        let start = std::time::Instant::now();
        for _ in 0..30 {
            lab.attempt("#1.address = copy".to_string()).unwrap();
        }
        println!("load {loaded:?}, 30 cases {:?}", start.elapsed());
    }
}
