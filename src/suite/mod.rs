pub(crate) mod tap;

use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::app::what_if::{Recording, Replay};

/// Pseudo-cluster the reconstructed failures are cached under.
pub const CLUSTER: &str = "tests";

/// Placeholder the suite command carries until the tap replaces it with its url.
pub const CLUSTER_ARG: &str = "localnet";

pub struct Case {
    pub name: String,
    /// `None` when nothing reported logs, as opposed to reporting none.
    pub logs: Option<Vec<String>>,
    pub err: Value,
    /// `None` when compute was never measured. Never defaulted to zero: the CU
    /// panel reading 0 is not a claim, but a 0 we invented would be.
    pub cu: Option<u64>,
    /// `transaction.message`, when a real serialized transaction was decoded.
    pub message: Option<Value>,
    pub fee: Option<u64>,
    /// False when the decoded account list could not be completed, so nothing
    /// derived from account indexes may be shown.
    pub accounts_complete: bool,
    /// Lamports the fee payer held, read live off the validator. A snapshot, not
    /// the transaction's pre-balance — a simulated transaction has none.
    pub payer_live: Option<u64>,
}

/// The project's test runner. `Anchor` gates starting a local validator, so
/// this is matched on, not just printed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Framework {
    Anchor,
    Mollusk,
    Cargo,
}

impl std::fmt::Display for Framework {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Anchor => "anchor",
            Self::Mollusk => "mollusk",
            Self::Cargo => "cargo",
        })
    }
}

pub fn detect(root: &Path) -> Option<(Framework, Vec<String>)> {
    let owned = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect();
    if root.join("Anchor.toml").is_file() {
        return Some((
            Framework::Anchor,
            owned(&[
                "anchor",
                "test",
                "--skip-local-validator",
                "--provider.cluster",
                CLUSTER_ARG,
            ]),
        ));
    }
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).ok()?;
    let framework = if manifest.contains("mollusk") {
        //TODO
        Framework::Mollusk
    } else {
        Framework::Cargo
    };
    Some((framework, owned(&["cargo", "test", "--", "--nocapture"])))
}

pub fn available(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// The running suite, so quitting the run screen can kill it.
static SUITE: Mutex<Option<Child>> = Mutex::new(None);

/// Combined stdout+stderr: frameworks split program logs across both. Each line
/// also goes to `on_line` as it arrives, interleaved in the order it was read.
/// Also whether the suite passed.
pub fn run(root: &Path, command: &[String], on_line: &(dyn Fn(&str) + Sync)) -> std::io::Result<(String, bool)> {
    let mut suite = Command::new(&command[0]);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut suite, 0);
    let mut child = suite
        .args(&command[1..])
        .current_dir(root)
        // litesvm / solana-program-test only emit program logs at this level.
        .env(
            "RUST_LOG",
            std::env::var("RUST_LOG").unwrap_or_else(|_| "solana_runtime::message_processor=debug".to_string()),
        )
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    *SUITE.lock().expect("suite lock") = Some(child);

    fn drain(pipe: Option<impl std::io::Read>, on_line: &(dyn Fn(&str) + Sync)) -> String {
        use std::io::BufRead;
        let mut all = String::new();
        let Some(pipe) = pipe else { return all };
        for line in std::io::BufReader::new(pipe).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line);
            on_line(line.trim_end_matches('\r'));
            all.push_str(&line);
            all.push('\n');
        }
        all
    }
    let (out, err) = std::thread::scope(|scope| {
        let err = scope.spawn(|| drain(stderr, on_line));
        (drain(stdout, on_line), err.join().unwrap_or_default())
    });
    let passed = match SUITE.lock().expect("suite lock").take() {
        Some(mut child) => child.wait()?.success(),
        None => false, // aborted
    };
    Ok((format!("{out}{err}"), passed))
}

/// Kills the suite if it is still running, and all it started: killing `anchor`
/// alone leaves cargo building.
pub fn abort() {
    #[cfg(unix)]
    if let Some(child) = &*SUITE.lock().expect("suite lock") {
        let group = format!("-{}", child.id());
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
    }
    kill(&SUITE);
}

pub struct Validator(Arc<Mutex<Option<Child>>>);

pub const TTL: u64 = 180;

/// 100 SOL, the top-up for a provider wallet on a validator we did not start.
const TOP_UP: u64 = 100_000_000_000;

fn kill(slot: &Mutex<Option<Child>>) {
    if let Some(mut child) = slot.lock().expect("validator lock").take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// A built program, as `target/deploy` holds it.
#[derive(PartialEq, Debug)]
pub struct Program {
    keypair: PathBuf,
    binary: PathBuf,
}

/// The programs a new validator can start with, so nothing has to be deployed.
/// None when Anchor.toml has a deploy hook, which only a deploy runs.
pub fn programs(root: &Path) -> Vec<Program> {
    let config = std::fs::read_to_string(root.join("Anchor.toml")).unwrap_or_default();
    let hooks = crate::workspace::parse(&config).remove("hooks").unwrap_or_default();
    if hooks.keys().any(|hook| hook.ends_with("deploy")) {
        return Vec::new();
    }
    let program = |file: std::fs::DirEntry| {
        let binary = file.path();
        let name = binary.file_name()?.to_str()?.strip_suffix(".so")?;
        let keypair = binary.with_file_name(format!("{name}-keypair.json"));
        keypair.is_file().then_some(Program { keypair, binary })
    };
    let files = std::fs::read_dir(root.join("target/deploy"));
    files.into_iter().flatten().flatten().filter_map(program).collect()
}

impl Validator {
    /// The one already serving localnet, if any.
    pub fn running(root: &Path) -> Option<Self> {
        if !crate::app::solana::healthy("localnet") {
            return None;
        }
        if let Some(wallet) = wallet(root) {
            crate::app::solana::airdrop("localnet", &wallet, TOP_UP);
        }
        Some(Validator(Arc::default()))
    }

    pub fn start(root: &Path, programs: &[Program]) -> std::io::Result<Self> {
        let wallet = wallet(root);
        let mut command = Command::new("solana-test-validator");
        command
            .args(["--reset", "--quiet", "--ledger"])
            .arg(root.join("test-ledger"));
        if let Some(wallet) = &wallet {
            command.args(["--mint", wallet]);
        }
        for Program { keypair, binary } in programs {
            command.arg("--upgradeable-program").args([keypair, binary]);
            command.arg(wallet.as_deref().unwrap_or("none"));
        }
        let child = command.current_dir(root).stdout(std::process::Stdio::null()).spawn()?;
        let validator = Validator(Arc::new(Mutex::new(Some(child))));
        for _ in 0..100 {
            if crate::app::solana::healthy("localnet") {
                return Ok(validator);
            }
            let exited = validator
                .0
                .lock()
                .expect("validator lock")
                .as_mut()
                .and_then(|child| child.try_wait().ok())
                .flatten();
            if let Some(status) = exited {
                return Err(std::io::Error::other(format!("solana-test-validator exited: {status}")));
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        Err(std::io::Error::other("solana-test-validator never became healthy"))
    }

    /// Kills it `secs` from now, in the background.
    pub fn expire_after(&self, secs: u64) {
        let slot = Arc::clone(&self.0);
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(secs));
            kill(&slot);
        });
    }

    /// Kills it now. Nothing left to fetch, so nothing to keep it up for.
    pub fn stop(&self) {
        kill(&self.0);
    }
}

impl Drop for Validator {
    fn drop(&mut self) {
        kill(&self.0);
    }
}

fn wallet(root: &Path) -> Option<String> {
    let configured = std::fs::read_to_string(root.join("Anchor.toml"))
        .ok()
        .and_then(|text| crate::workspace::parse(&text).get("provider")?.get("wallet").cloned())
        .unwrap_or_else(|| "~/.config/solana/id.json".to_string()); // anchor's own default
    let path = match configured.strip_prefix("~") {
        Some(rest) => crate::workspace::home().join(rest.trim_start_matches(['/', std::path::MAIN_SEPARATOR])),
        None => root.join(configured),
    };
    let output = Command::new("solana-keygen").arg("pubkey").arg(path).output().ok()?;
    let address = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let plausible = (32..=44).contains(&address.len())
        && address.chars().all(|c| c.is_ascii_alphanumeric())
        && crate::app::solana::bs58_decode(&address).len() == 32;
    plausible.then_some(address)
}

// ---------------------------------------------------------------- setup errors

/// What stopped the suite before any test ran.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    /// rustc or tsc refused to build.
    Compile,
    /// The process died first: anchor's own CLI, or an exception thrown while
    /// the tests were loading. Both print `Error: ..`, and neither is a build.
    Startup,
}

/// The first error from a suite that stopped before running any test.
pub struct SetupError {
    pub stage: Stage,
    /// The first error line, verbatim.
    pub headline: String,
    /// The `-->` line rustc points with, when it printed one.
    pub location: Option<String>,
    /// How many errors of that stage were printed, not just the first.
    pub count: usize,
}

/// Why the suite never ran a test, if that is what happened.
///
/// Only meaningful when the suite produced no transactions: a build that fails
/// never reaches the tests, so "no failed transaction" is the wrong thing to
/// tell the user — the error they need is further up their scrollback.
pub fn setup_error(output: &str) -> Option<SetupError> {
    // The suite ran, so any `error:` lines after this are its own assertions
    // failing, not the build refusing to produce a binary.
    if output.contains("test result:") || output.contains(" passing") {
        return None;
    }
    let lines: Vec<&str> = output.lines().map(str::trim_end).collect();
    let (first, stage) = lines
        .iter()
        .enumerate()
        .find_map(|(i, line)| Some((i, stage_of(line)?)))?;
    Some(SetupError {
        stage,
        headline: lines[first].trim().to_string(),
        // rustc puts the path on the next line; tsc puts it in the error line.
        location: lines
            .get(first + 1)
            .map(|line| line.trim())
            .filter(|line| line.starts_with("--> "))
            .map(|line| line.trim_start_matches("--> ").to_string()),
        count: lines.iter().filter(|line| stage_of(line) == Some(stage)).count(),
    })
}

/// Which stage a line reports an error from, if any. Kept narrow on purpose:
/// a false positive would blame the build for a problem in the program.
fn stage_of(line: &str) -> Option<Stage> {
    let line = line.trim();
    if line.starts_with("error[E") || line.contains(" - error TS") {
        return Some(Stage::Compile);
    }
    // rustc's parse errors carry no code: `error: expected expression`. Cargo
    // and rustc also print bare summaries of the errors already listed, which
    // are not errors of their own.
    if let Some(rest) = line.strip_prefix("error: ") {
        let summary = ["could not compile", "aborting due to", "test failed"]
            .iter()
            .any(|prefix| rest.starts_with(prefix));
        return (!summary).then_some(Stage::Compile);
    }
    line.starts_with("Error: ").then_some(Stage::Startup)
}

pub fn failed_signatures(output: &str, cluster: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for token in output.split(|c: char| !c.is_ascii_alphanumeric()) {
        if !crate::app::solana::is_signature(token)
            || token.len() > 90
            || found.iter().any(|seen| seen == token)
            || crate::app::solana::bs58_decode(token).len() != 64
        {
            continue;
        }
        if crate::app::solana::fetch(cluster, token).is_ok_and(|value| !value["result"]["meta"]["err"].is_null()) {
            found.push(token.to_string());
        } else {
            crate::app::solana::evict(cluster, token);
        }
    }
    found
}

/// Lines the runtime and the System Program log without a `Program ` prefix:
/// the account a CPI failed on, and why an account could not be created or paid.
const RUNTIME_LINES: [&str; 7] = [
    "'s signer privilege escalated",
    "'s writable privilege escalated",
    "Instruction references an unknown account ",
    "Unknown program ",
    "Allocate: account ",
    "Create Account: account ",
    "Transfer: insufficient lamports ",
];

fn log_line(line: &str) -> Option<&str> {
    let start = match RUNTIME_LINES.iter().find_map(|marker| line.find(marker)) {
        // `<key>'s signer privilege escalated`: the key runs back to the quote.
        Some(at) if line[at..].starts_with("'s ") => line[..at]
            .rfind(|c: char| !c.is_ascii_alphanumeric())
            .map_or(0, |i| i + 1),
        Some(at) => at,
        None => line.find("Program ")?,
    };
    Some(line[start..].trim_end().trim_end_matches([',', '\'', '"', ' ']))
}

fn test_name(line: &str) -> Option<String> {
    let line = line.trim();
    if let Some(rest) = line.strip_prefix("---- ") {
        return rest.strip_suffix(" stdout ----").map(str::to_string);
    }
    if let Some(rest) = line.strip_prefix("test ") {
        let name = rest.split(" ... ").next().unwrap_or(rest);
        return (!name.is_empty() && !name.starts_with("result:")).then(|| name.to_string());
    }
    // mocha: `✔ does the thing (41ms)` while running, `1) does the thing` when reporting.
    let rest = ["✔ ", "✓ ", "✗ ", "✘ ", "✖ ", "✕ "]
        .iter()
        .find_map(|mark| line.strip_prefix(mark))
        .or_else(|| {
            let (number, rest) = line.split_once(") ")?;
            number.chars().all(|c| c.is_ascii_digit()).then_some(rest)
        })?;
    let name = rest.trim().trim_end_matches(':').trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The error text alone: pasted logs carry the quotes, brackets and fields of
/// whatever printed them, `0x7d3'], 'unitsConsumed': 35830}`.
fn clean(text: &str) -> &str {
    let end = text
        .find(['"', '\'', '`', '\\', '[', ']', '{', '}'])
        .unwrap_or(text.len());
    text[..end].trim().trim_end_matches(['.', ','])
}

fn error_value(index: usize, message: &str) -> Value {
    let message = clean(message);
    let code = message.split_once("0x").and_then(|(_, hex)| {
        let digits: String = hex.chars().take_while(char::is_ascii_hexdigit).collect();
        u32::from_str_radix(&digits, 16).ok()
    });
    match code {
        Some(code) => json!({"InstructionError": [index, {"Custom": code}]}),
        None => json!({"InstructionError": [index, message]}),
    }
}

/// The number after `key` in `text`, skipping what is between: `Custom: 6001`,
/// `"Custom":6001` and `Custom(6001)` all read 6001.
fn number_after(text: &str, key: &str) -> Option<u64> {
    let rest = &text[text.find(key)? + key.len()..];
    let digits: String = rest
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// A failure told only by the client's error text, with no program logs:
/// `Error processing Instruction 0: custom program error: 0x1771`, Anchor's
/// thrown `AnchorError … Error Number: 2006`, an `InstructionError` value, or
/// the runtime's own words, `Blockhash not found`.
fn text_case(output: &str) -> Option<Case> {
    let anchor = output
        .lines()
        .find_map(|line| line.find("AnchorError").map(|at| line[at..].trim()))
        .filter(|line| line.contains("Error Number:"));
    let processing = output
        .split_once("Error processing Instruction ")
        .and_then(|(_, rest)| {
            let (index, message) = rest.split_once(": ")?;
            // Pasted text wraps mid-message: `custom\nprogram error: 0x1`.
            let message: Vec<&str> = message.split_whitespace().take(12).collect();
            Some((index.trim().parse().ok()?, message.join(" ")))
        });
    let instruction = number_after(output, "InstructionError");
    let err = if let Some((index, message)) = processing {
        error_value(index, &message)
    } else if let Some(number) = anchor.and_then(|line| number_after(line, "Error Number:")) {
        json!({"InstructionError": [instruction.unwrap_or(0), {"Custom": number}]})
    } else if let Some(custom) = output
        .find("InstructionError")
        .and_then(|at| number_after(&output[at..], "Custom"))
    {
        json!({"InstructionError": [instruction.unwrap_or(0), {"Custom": custom}]})
    } else if let Some(at) = output.find("custom program error: 0x") {
        error_value(0, &output[at..])
    } else {
        json!(output.lines().find_map(crate::app::errors::solana::variant)?)
    };
    Some(Case {
        name: String::new(),
        err,
        // Anchor's line reads the same as the program logged it.
        logs: Some(
            anchor
                .map(|line| format!("Program log: {}", clean(line)))
                .into_iter()
                .collect(),
        ),
        cu: None,
        message: None,
        fee: None,
        accounts_complete: true,
        payer_live: None,
    })
}

pub fn cases(output: &str) -> Vec<Case> {
    // Logs pasted as one array on one line: one entry per line.
    let split = output
        .replace("\"Program ", "\n\"Program ")
        .replace("'Program ", "\n'Program ");
    let lines: Vec<&str> = split.lines().collect();
    let names: Vec<(usize, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, line)| test_name(line).map(|name| (i, name)))
        .collect();

    let mut done: Vec<(usize, Case)> = Vec::new();
    let mut open: Option<(Vec<String>, u32)> = None;
    let mut depth = 0usize;

    for (index, raw) in lines.iter().enumerate() {
        let Some(line) = log_line(raw) else { continue };
        let Some(rest) = line.strip_prefix("Program ") else {
            if let Some((logs, _)) = open.as_mut() {
                logs.push(line.to_string());
            }
            continue;
        };

        if let Some((_, tail)) = rest.split_once(" invoke [") {
            depth = tail.trim_end_matches(']').parse().unwrap_or(depth + 1);
            if depth == 1 && open.is_none() {
                open = Some((Vec::new(), 0));
            }
        }
        let Some((logs, cu)) = open.as_mut() else { continue };
        logs.push(line.to_string());

        if depth == 1
            && let Some((_, tail)) = rest.split_once(" consumed ")
            && let Some(consumed) = tail.split(' ').next().and_then(|v| v.parse::<u32>().ok())
        {
            *cu += consumed;
        }
        let failed = rest.split_once(" failed: ");
        if rest.ends_with(" success") || failed.is_some() {
            depth = depth.saturating_sub(1);
        }
        if let Some((_, message)) = failed
            && depth == 0
        {
            let (logs, cu) = open.take().expect("open case");
            done.push((
                index,
                Case {
                    name: String::new(),
                    err: error_value(0, message),
                    logs: Some(logs),
                    cu: Some(u64::from(cu)),
                    message: None,
                    fee: None,
                    accounts_complete: true,
                    payer_live: None,
                },
            ));
        } else if depth == 0 {
            open = None; // the transaction succeeded, nothing to diagnose
        }
    }

    let mut cases: Vec<Case> = Vec::new();
    for (index, mut case) in done {
        case.name = nearest_name(&names, index, cases.len());
        if !cases.iter().any(|seen| seen.logs == case.logs) {
            cases.push(case);
        }
    }
    if cases.is_empty()
        && let Some(mut case) = text_case(output)
    {
        case.name = nearest_name(&names, 0, 0);
        cases.push(case);
    }
    cases
}

/// A recorded failure: the validator's own account of why the call failed,
/// which the suite output no longer carries once anchor's client has turned it
/// into a thrown string.
pub fn captured(capture: &tap::Capture) -> Option<Case> {
    // No simulation result: the call failed before execution, so the JSON-RPC
    // message is the whole of what is known.
    let refused = |rpc: &Value| json!(rpc["message"].as_str().unwrap_or("rpc error"));
    let err = capture
        .err
        .clone()
        .or_else(|| capture.rpc_error.as_ref().map(refused))?;
    let logs = capture.logs.clone();
    let decoded = capture.transaction.as_ref().and_then(tap::decode);
    let complete = decoded.as_ref().is_none_or(|message| message.accounts_complete);
    let message = decoded.map(|message| {
        let mut json = message.json;
        if !message.accounts_complete {
            // The indexes may point at addresses the message never carried.
            json["instructions"] = json!([]);
        }
        json
    });
    Some(Case {
        name: logs
            .iter()
            .flatten()
            .find_map(|line| instruction_name(line))
            .unwrap_or_default(),
        err,
        logs,
        cu: capture.cu,
        message,
        fee: capture.fee,
        accounts_complete: complete,
        payer_live: None,
    })
}

fn instruction_name(line: &str) -> Option<String> {
    let (_, name) = line.split_once("Program log: Instruction: ")?;
    Some(name.trim().to_string())
}

/// A transaction from a test run, as `solana::fetch` will return it.
pub struct Test {
    pub name: String,
    pub value: Value,
    pub replay: Option<Replay>,
}

impl Test {
    pub fn failed(&self) -> bool {
        !self.value["result"]["meta"]["err"].is_null()
    }
}

impl From<&Case> for Test {
    fn from(case: &Case) -> Self {
        Test {
            name: case.name.clone(),
            value: transaction_json(case),
            replay: None,
        }
    }
}

/// What a finished suite leaves to show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    /// This many transactions, all of which passed.
    Passed(usize),
    /// This many transactions failed.
    Failed(usize),
    /// The suite failed though every transaction passed: an assertion, which
    /// only its output explains.
    Assertion,
}

pub fn verdict(tests: &[Test], passed: bool) -> Verdict {
    match tests.iter().filter(|test| test.failed()).count() {
        0 if passed => Verdict::Passed(tests.len()),
        0 => Verdict::Assertion,
        failed => Verdict::Failed(failed),
    }
}

/// What the tap heard, in the order it was sent. A transaction that landed is
/// read back from the validator, which must still be up.
pub fn recorded(sent: Vec<(tap::Sent, Option<Replay>)>, cluster: &str) -> Vec<Test> {
    let test = |(sent, replay)| match sent {
        tap::Sent::Refused(capture) => {
            let mut case = captured(&capture)?;
            case.payer_live = payer_balance(&case, cluster);
            Some(Test {
                replay,
                ..Test::from(&case)
            })
        }
        tap::Sent::Landed(signature) => {
            let value = crate::app::solana::fetch(cluster, &signature).ok()?;
            // Kept with the run instead, under a name that says something.
            crate::app::solana::evict(cluster, &signature);
            let logs = value.pointer("/result/meta/logMessages").and_then(Value::as_array);
            let mut lines = logs.into_iter().flatten().filter_map(Value::as_str);
            Some(Test {
                name: lines
                    .find_map(instruction_name)
                    .unwrap_or_else(|| "transaction".to_string()),
                value,
                replay,
            })
        }
    };
    sent.into_iter().filter_map(test).collect()
}

/// What a case's fee payer holds, while the validator is still up. The payer is
/// whoever the decoded message says signed, not a wallet we assumed. Also
/// cached under our own cluster, because the validator is gone by the time
/// anyone clicks that account in the TUI.
fn payer_balance(case: &Case, cluster: &str) -> Option<u64> {
    let key = case.message.as_ref()?["accountKeys"][0].as_str()?;
    let cached = format!("account-{key}");
    // That cache never expires, and last run's balance would be a lie.
    crate::app::solana::evict(cluster, &cached);
    let value = crate::app::solana::fetch_account(cluster, key).ok()?;
    let _ = crate::app::solana::store(CLUSTER, &cached, &value);
    Some(crate::app::solana::parse_account(key, &value).lamports)
}

fn nearest_name(names: &[(usize, String)], index: usize, nth: usize) -> String {
    names
        .iter()
        .min_by_key(|(at, _)| at.abs_diff(index))
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| format!("failure {}", nth + 1))
}

/// A `getTransaction` response carrying only what we were actually told. Absent
/// evidence is left out rather than zeroed: a 0 we invented would read as a
/// measurement, and `parse` tolerates every one of these keys being missing.
pub(crate) fn transaction_json(case: &Case) -> Value {
    let mut meta = json!({"err": case.err});
    if let Some(logs) = &case.logs {
        meta["logMessages"] = json!(logs);
    }
    if let Some(cu) = case.cu {
        meta["computeUnitsConsumed"] = json!(cu);
    }
    if let Some(fee) = case.fee {
        meta["fee"] = json!(fee);
    }
    let message = case.message.clone().unwrap_or_else(|| {
        json!({
            "accountKeys": [],
            "instructions": [],
            "header": {"numRequiredSignatures": 0, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 0},
        })
    });
    // Ours, not the RPC's: a live balance snapshot and a completeness flag have no
    // place in `meta`, which is supposed to be what the chain recorded.
    let mut value = json!({"result": {"slot": 0, "meta": meta, "transaction": {"message": message}}});
    value["patp"] = json!({"payerBalance": case.payer_live, "accountsComplete": case.accounts_complete});
    value
}

/// Stores the tests as one more run in the runs file, and moves the replays
/// into `recording`. Returns the key of the one to open: the latest failure, or
/// the latest of all.
pub fn stash(tests: Vec<Test>, recording: &mut Recording) -> std::io::Result<String> {
    let latest = tests.iter().rposition(Test::failed).unwrap_or(tests.len() - 1);
    let mut run = serde_json::Map::new();
    let mut named = Vec::new();
    for (index, test) in tests.into_iter().enumerate() {
        let name = match test.name.trim() {
            "" => format!("failure {}", index + 1),
            name => name.to_string(),
        };
        let name = unique(&run, name);
        run.insert(name.clone(), test.value);
        named.push((name, test.replay));
    }
    let number = crate::app::solana::store_run(CLUSTER, run)?;
    let open = format!("{number}/{}", named[latest].0);
    let replays = named
        .into_iter()
        .filter_map(|(name, replay)| Some((format!("{number}/{name}"), replay?)));
    recording.replays.extend(replays);
    Ok(open)
}

/// Two transactions with one name: number the later ones rather than lose them,
/// counting up past any name already taken, `foo #2` included.
fn unique(run: &serde_json::Map<String, Value>, name: String) -> String {
    if !run.contains_key(&name) {
        return name;
    }
    (2..)
        .map(|n| format!("{name} #{n}"))
        .find(|candidate| !run.contains_key(candidate))
        .unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    const MOCHA: &str = r#"
  my program
Error: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006.
    logs: [
      'Program Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS invoke [1]',
      'Program log: Instruction: Deposit',
      'Program log: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.',
      'Program Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS consumed 4521 of 200000 compute units',
      'Program Fg6PaFpoGXkYsidMpWTK6W2BeZ7FEfcYkg476zPFsLnS failed: custom program error: 0x7d6',
    ]
    1) deposits into the vault
"#;

    const CARGO: &str = r#"
---- tests::transfer_fails stdout ----
[2026-10-26T00:00:00Z DEBUG solana_runtime::message_processor::stable_log] Program 11111111111111111111111111111111 invoke [1]
[2026-10-26T00:00:00Z DEBUG solana_runtime::message_processor::stable_log] Program 11111111111111111111111111111111 consumed 150 of 200000 compute units
[2026-10-26T00:00:00Z DEBUG solana_runtime::message_processor::stable_log] Program 11111111111111111111111111111111 failed: insufficient funds for instruction
"#;

    /// The deterministic part: each error class is a real recorded RPC envelope
    /// replayed through the same pipeline, with no validator and no network. A
    /// new class is a new envelope, not new code. Each row asserts only the
    /// evidence that envelope genuinely carried.
    #[test]
    fn every_error_class_diagnoses_from_its_recorded_envelope() {
        use super::tap as rpc_tap;

        let rebuild = |request: &str, response: &str| {
            let capture = rpc_tap::capture(request.as_bytes(), response.as_bytes()).expect("captured");
            let case = super::captured(&capture).expect("one case");
            let tx = crate::app::solana::parse("t", super::CLUSTER, &super::transaction_json(&case));
            (case, tx)
        };

        for (response, headline, cu, instruction) in [
            (rpc_tap::SEND_ZERO_AMOUNT, "ZeroAmount", 4340, "Deposit"),
            (rpc_tap::SEND_INSUFFICIENT_FUNDS, "InsufficientFunds", 4367, "Withdraw"),
            (rpc_tap::SEND_NOT_INITIALIZED, "AccountNotInitialized", 2471, "Deposit"),
        ] {
            let (case, tx) = rebuild(rpc_tap::SEND_REQUEST, response);
            let failure = tx.failure.as_ref().expect("diagnosed");
            assert!(failure.headline.starts_with(headline), "{}", failure.headline);
            // the evidence the suite's own output had lost
            assert_eq!(tx.cu, cu, "compute units, as the validator measured them");
            assert_eq!(tx.fee, 5000);
            assert!(!tx.logs.is_empty(), "real program logs");
            assert_eq!(tx.nodes.len(), 1, "an execution tree, from those logs");
            // and the accounts, decoded from the request's own transaction
            assert_eq!(tx.accounts.len(), 3);
            assert_eq!(tx.accounts[0].key, "4AvpokDPwAV5MBwY4VahxddcDF9AHJHCDbpbUdfUpjWa");
            assert_eq!(tx.accounts[0].role(), "signer, writable");
            assert!(tx.accounts_complete);
            assert_eq!(case.name, instruction, "named after the instruction that failed");
        }

        // A failure before execution: nothing ran, so nothing is claimed to have.
        let (_, tx) = rebuild(rpc_tap::BARE_REQUEST, rpc_tap::SIG_VERIFY);
        let failure = tx.failure.as_ref().expect("diagnosed");
        assert!(
            failure.headline.contains("signature verification"),
            "{}",
            failure.headline
        );
        assert!(tx.logs.is_empty(), "no logs were reported, and none are invented");
        assert_eq!(tx.cu, 0);
        assert!(tx.accounts.is_empty(), "no transaction was decodable");
        assert!(tx.payer.is_none());
    }

    #[test]
    fn the_run_is_recorded_in_the_order_it_was_sent() {
        let landed = json!({"result": {"meta": {
            "err": {"InstructionError": [0, {"Custom": 6002}]},
            "logMessages": ["Program log: Instruction: Second"],
        }}});
        crate::app::solana::remember("suite-order", "signature", landed);
        let refused = super::tap::Capture {
            err: Some(json!({"InstructionError": [0, {"Custom": 6000}]})),
            logs: Some(vec!["Program log: Instruction: First".to_string()]),
            ..Default::default()
        };
        let sent = vec![
            (super::tap::Sent::Refused(refused), None),
            (super::tap::Sent::Landed("signature".to_string()), None),
        ];
        let tests = super::recorded(sent, "suite-order");
        let names: Vec<&str> = tests.iter().map(|test| test.name.as_str()).collect();
        assert_eq!(names, ["First", "Second"], "the latest failure is the last one");
    }

    #[test]
    fn a_new_validator_starts_with_the_programs_that_were_built() {
        let root = std::env::temp_dir().join(format!("panic-programs-{}", std::process::id()));
        let deploy = root.join("target/deploy");
        std::fs::create_dir_all(&deploy).unwrap();
        for file in ["built.so", "built-keypair.json", "no_key.so", "no_binary-keypair.json"] {
            std::fs::write(deploy.join(file), "").unwrap();
        }
        let built = super::Program {
            keypair: deploy.join("built-keypair.json"),
            binary: deploy.join("built.so"),
        };
        assert_eq!(super::programs(&root), [built]);

        std::fs::write(root.join("Anchor.toml"), "[hooks]\npost-deploy = \"./init.sh\"").unwrap();
        assert_eq!(super::programs(&root), [], "a deploy hook needs its deploy");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn available_distinguishes_missing_from_failing() {
        assert!(super::available("cargo"));
        assert!(!super::available("panic-no-such-program"));
    }

    #[test]
    fn unique_names_never_collide() {
        let mut run = serde_json::Map::new();
        for name in ["foo", "foo #2", "foo", "foo"] {
            let name = super::unique(&run, name.to_string());
            run.insert(name, serde_json::Value::Null);
        }
        let names: Vec<&String> = run.keys().collect();
        assert_eq!(names, ["foo", "foo #2", "foo #3", "foo #4"]);
    }

    #[test]
    fn scrapes_failures_from_both_report_styles() {
        let cases = super::cases(MOCHA);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].name, "deposits into the vault");
        assert_eq!(cases[0].cu, Some(4521));
        assert_eq!(cases[0].err["InstructionError"][1]["Custom"], 2006);
        assert_eq!(cases[0].logs.as_deref().map(<[String]>::len), Some(5));

        let cases = super::cases(CARGO);
        assert_eq!(cases.len(), 1);
        assert_eq!(cases[0].name, "tests::transfer_fails");
        assert_eq!(
            cases[0].err["InstructionError"][1],
            "insufficient funds for instruction"
        );

        // the reconstructed response drives the normal parse + diagnose path
        let cases = super::cases(MOCHA);
        let tx = crate::app::solana::parse("deposit", super::CLUSTER, &super::transaction_json(&cases[0]));
        let failure = tx.failure.expect("diagnosed");
        assert_eq!(tx.nodes.len(), 1);
        assert_eq!(tx.cu, 4521);
        assert!(failure.headline.starts_with("ConstraintSeeds"), "{}", failure.headline);
        assert_eq!(failure.account.as_deref(), Some("vault"));

        // a suite that only prints successful transactions yields nothing to open
        assert!(
            super::cases(
                "Program 11111111111111111111111111111111 invoke [1]\nProgram 11111111111111111111111111111111 success"
            )
            .is_empty()
        );
    }
}
