//! Records the RPC conversation between a test suite and the validator.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::app::solana;
use crate::app::what_if::{self, Accounts, Replay};

#[derive(Debug, Default, Clone)]
pub struct Capture {
    /// The execution error, when simulation got as far as executing.
    pub err: Option<Value>,
    /// The JSON-RPC error itself (code, message), for failures that carry no
    /// simulation result at all — a bad blockhash, a signature that did not verify.
    pub rpc_error: Option<Value>,
    /// `None` means the validator reported no logs; `Some(vec![])` means it
    /// reported an empty list.
    pub logs: Option<Vec<String>>,
    /// `None` means unmeasured, `Some(0)` means measured as zero.
    pub cu: Option<u64>,
    /// The fee the simulation reported, when it reported one.
    pub fee: Option<u64>,
    /// The serialized transaction from the request, still encoded.
    pub transaction: Option<(String, String)>,
}

/// A transaction the suite sent, and the accounts it was about to run against.
#[derive(Clone)]
pub enum Sent {
    /// The validator took it. Whether it then failed is for the chain to say.
    Landed {
        signature: String,
        replay: Option<Replay>,
    },
    Refused {
        capture: Capture,
        replay: Option<Replay>,
    },
}

#[derive(Default, Clone)]
pub struct Record {
    /// Oldest first.
    pub sent: Vec<Sent>,
    pub programs: Accounts,
}

pub struct Tap {
    port: u16,
    record: Arc<Mutex<Record>>,
    stop: Arc<AtomicBool>,
}

/// Where the port scan starts. The pair is `P` (http) and `P+1` (websocket),
/// because web3.js derives the latter from the former.
const BASE: u16 = 18899;

const UPGRADEABLE_LOADER: &str = "BPFLoaderUpgradeab1e11111111111111111111111";

impl Tap {
    pub fn start(upstream_http: &str, upstream_ws: &str) -> std::io::Result<Self> {
        let (http, ws, port) = bind_pair()?;
        let record: Arc<Mutex<Record>> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));

        let upstream = upstream_http.to_string();
        let (recorded, stopped) = (Arc::clone(&record), Arc::clone(&stop));
        std::thread::spawn(move || {
            for stream in http.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let (upstream, recorded) = (upstream.clone(), Arc::clone(&recorded));
                std::thread::spawn(move || serve(stream, &upstream, &recorded));
            }
        });

        let target = upstream_ws.to_string();
        let stopped = Arc::clone(&stop);
        std::thread::spawn(move || {
            for stream in ws.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                let Ok(client) = stream else { continue };
                let Ok(server) = TcpStream::connect(&target) else {
                    continue;
                };
                relay(client, server);
            }
        });

        Ok(Tap { port, record, stop })
    }

    /// The url to point the suite at.
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Everything seen so far.
    pub fn record(&self) -> Record {
        self.record.lock().expect("record").clone()
    }
}

impl Drop for Tap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // `accept` is blocking, so knock on both doors to let the loops notice.
        for port in [self.port, self.port + 1] {
            let _ = TcpStream::connect(("127.0.0.1", port));
        }
    }
}

fn bind_pair() -> std::io::Result<(TcpListener, TcpListener, u16)> {
    let mut last = None;
    for port in BASE..BASE + 50 {
        let Ok(http) = TcpListener::bind(("127.0.0.1", port)) else {
            continue;
        };
        match TcpListener::bind(("127.0.0.1", port + 1)) {
            Ok(ws) => return Ok((http, ws, port)),
            Err(err) => last = Some(err), // keep `http` bound until we drop it here
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no free port pair for the rpc tap")))
}

/// Byte-for-byte both ways. The websocket handshake and frames are none of our
/// business; we only need `confirmTransaction` to work.
fn relay(client: TcpStream, server: TcpStream) {
    for (mut from, mut to) in [
        (client.try_clone(), server.try_clone()),
        (server.try_clone(), client.try_clone()),
    ]
    .into_iter()
    .filter_map(|(from, to)| Some((from.ok()?, to.ok()?)))
    {
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut from, &mut to);
            // Close the other half too, or the peer waits forever.
            let _ = to.shutdown(std::net::Shutdown::Both);
        });
    }
}

/// Reads one request, forwards it, writes the reply back. One request per
/// connection, closed explicitly so a keep-alive client does not wait on a
/// socket we are finished with.
fn serve(stream: TcpStream, upstream: &str, recorded: &Mutex<Record>) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(stream) => stream,
        Err(_) => return,
    });
    let Some((method_line, length)) = read_head(&mut reader) else {
        return;
    };
    let mut body = vec![0u8; length];
    if reader.read_exact(&mut body).is_err() {
        return;
    }

    // Before forwarding: running the transaction changes the very accounts a
    // what-if has to start from.
    let replay = snapshot(upstream, &body, recorded);
    let (status, reply) = forward(upstream, &body);
    // Record before replying: once the caller has its answer it may ask for
    // `record()` straight away, and parsing is cheap next to the round trip.
    if method_line.starts_with("POST")
        && let Some(sent) = sent(&body, &reply, replay)
    {
        recorded.lock().expect("record").sent.push(sent);
    }
    let mut stream = stream;
    let head = format!(
        "HTTP/1.1 {status} \r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&reply);
    let _ = stream.flush();
    let _ = stream.shutdown(std::net::Shutdown::Write);
}

/// Request line plus `Content-Length`. Other headers are the client's business.
fn read_head(reader: &mut impl BufRead) -> Option<(String, usize)> {
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut length = 0usize;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let line = line.trim_end();
        if line.is_empty() {
            return Some((first.trim_end().to_string(), length));
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        }
    }
}

fn forward(upstream: &str, body: &[u8]) -> (u16, Vec<u8>) {
    let agent: ureq::Agent = ureq::Agent::config_builder().http_status_as_error(false).build().into();
    match agent
        .post(upstream)
        .header("Content-Type", "application/json")
        .send(body)
    {
        Ok(mut response) => {
            let status = response.status().as_u16();
            let reply = response.body_mut().read_to_vec().unwrap_or_default();
            (status, reply)
        }
        Err(err) => (
            502,
            format!(
                r#"{{"jsonrpc":"2.0","id":0,"error":{{"code":-32603,"message":"rpc tap could not reach the validator: {err}"}}}}"#
            )
            .into_bytes(),
        ),
    }
}

fn sent(request: &[u8], reply: &[u8], replay: Option<Replay>) -> Option<Sent> {
    if let Some(capture) = capture(request, reply) {
        return Some(Sent::Refused { capture, replay });
    }
    if is_deploy(&decode(&transaction(&serde_json::from_slice(request).ok()?)?)?) {
        return None;
    }
    let reply: Value = serde_json::from_slice(reply).ok()?;
    Some(Sent::Landed {
        // Only `sendTransaction` answers with a bare signature.
        signature: reply["result"].as_str()?.to_string(),
        replay,
    })
}

/// `anchor test` deploys through the same url, in hundreds of writes. Naming
/// the loader is not deploying: calling it is.
fn is_deploy(message: &solana::Message) -> bool {
    let calls = message.json["instructions"].as_array().into_iter().flatten();
    calls
        .filter_map(|call| message.json["accountKeys"].get(call["programIdIndex"].as_u64()? as usize))
        .any(|program| program == UPGRADEABLE_LOADER)
}

/// The accounts a transaction is about to run against. None for anything else,
/// for deploys, and when the message does not name all its accounts.
fn snapshot(upstream: &str, request: &[u8], recorded: &Mutex<Record>) -> Option<Replay> {
    let request: Value = serde_json::from_slice(request).ok()?;
    let message = decode(&transaction(&request)?)?;
    let keys = message.json["accountKeys"].as_array()?;
    let mut keys: Vec<String> = keys.iter().filter_map(Value::as_str).map(str::to_string).collect();
    if !message.accounts_complete || is_deploy(&message) {
        return None;
    }
    keys.push(what_if::CLOCK.to_string());
    // Programs are large and do not change under a running suite.
    let known: Vec<String> = recorded
        .lock()
        .expect("record")
        .programs
        .keys()
        .map(ToString::to_string)
        .collect();
    keys.retain(|key| !known.contains(key));

    // Processed: the transaction before this one may not be confirmed yet.
    let fetch = |keys: &[String]| -> Option<Accounts> {
        let values = solana::accounts_info_sparse(upstream, keys, "processed").ok()?;
        let found = keys.iter().zip(&values);
        Some(
            found
                .filter_map(|(key, value)| Some((key.parse().ok()?, what_if::account(value.as_ref()?)?)))
                .collect(),
        )
    };
    let (programs, mut accounts): (Accounts, Accounts) = fetch(&keys)?.into_iter().partition(|(_, a)| a.executable);
    // An upgradeable program is a pointer, after a 4-byte tag, to its code. A
    // token account starts with its mint, which knows the decimals.
    let code = programs
        .values()
        .filter(|program| program.owner.to_string() == UPGRADEABLE_LOADER)
        .filter_map(|program| program.data.get(4..36));
    let tokens = accounts.values().filter(|account| what_if::is_token(account));
    let mints = tokens.map(|token| solana::bs58_encode(&token.data[..32]));
    let mut more: Vec<String> = mints.filter(|mint| !keys.contains(mint)).collect();
    more.extend(code.map(solana::bs58_encode));
    more.sort();
    more.dedup();
    let more = if more.is_empty() {
        Accounts::new()
    } else {
        fetch(&more)?
    };
    let (code, mints): (Accounts, Accounts) = more
        .into_iter()
        .partition(|(_, account)| account.owner.to_string() == UPGRADEABLE_LOADER);
    accounts.extend(mints);
    recorded
        .lock()
        .expect("record")
        .programs
        .extend(programs.into_iter().chain(code));
    Replay::new(&message.json, accounts)
}

/// The serialized transaction in a request, and how it is encoded.
fn transaction(request: &Value) -> Option<(String, String)> {
    if !matches!(request["method"].as_str()?, "sendTransaction" | "simulateTransaction") {
        return None;
    }
    let encoding = request["params"][1]["encoding"].as_str().unwrap_or("base58"); // the rpc's own default
    Some((request["params"][0].as_str()?.to_string(), encoding.to_string()))
}

pub fn decode((transaction, encoding): &(String, String)) -> Option<solana::Message> {
    solana::decode_message(&match encoding.as_str() {
        "base64" => solana::base64_decode(transaction),
        _ => solana::bs58_decode(transaction),
    })
}

/// Pulls the evidence out of one request/response pair. `None` for calls we do
/// not care about and for calls that did not fail.
pub fn capture(request: &[u8], response: &[u8]) -> Option<Capture> {
    let request: Value = serde_json::from_slice(request).ok()?;
    let response: Value = serde_json::from_slice(response).ok()?;
    let method = request["method"].as_str()?;
    if !matches!(method, "sendTransaction" | "simulateTransaction") {
        return None;
    }

    let mut capture = Capture {
        transaction: transaction(&request),
        ..Capture::default()
    };

    // Two envelopes for the same evidence: `sendTransaction` reports a preflight
    // failure as a JSON-RPC error with the simulation result in `error.data`,
    // while `simulateTransaction` reports it as a successful call whose
    // `result.value` carries the error.
    let simulation = if let Some(error) = response.get("error") {
        capture.rpc_error = Some(error.clone());
        error.get("data").cloned()
    } else {
        response.pointer("/result/value").cloned()
    };

    if let Some(simulation) = simulation {
        capture.err = simulation.get("err").filter(|err| !err.is_null()).cloned();
        capture.logs = simulation.get("logs").and_then(Value::as_array).map(|logs| {
            logs.iter()
                .filter_map(|line| line.as_str().map(str::to_string))
                .collect()
        });
        capture.cu = simulation.get("unitsConsumed").and_then(Value::as_u64);
        capture.fee = simulation.get("fee").and_then(Value::as_u64);
    }

    (capture.err.is_some() || capture.rpc_error.is_some()).then_some(capture)
}

pub fn upstreams(http_url: &str) -> Option<(String, String)> {
    let authority = http_url.split("//").nth(1)?.trim_end_matches('/');
    let (host, port) = authority.rsplit_once(':')?;
    let port: u16 = port.parse().ok()?;
    Some((http_url.to_string(), format!("{host}:{}", port + 1)))
}

#[cfg(test)]
pub(crate) const SEND_REQUEST: &str = r#"{"method":"sendTransaction","jsonrpc":"2.0","params":["AfSy75UYfC5/xmFP1Hd8gO8Vu0geDdQzuj5WLI4qJYYsQEn0XwZTpgjEqd9ckVHTpNRba0/6GyXownQlfG/0yg8BAAEDLx4ltv4cNg/di2S86vuA4E3qJNuvihourXXY3U52DuPbag3ET21NbKxooWvwVPaDLUhHK/DSbdV2hZhptB5cOBgsSWdaqyP+U9/PEL8k34Jz6LX9gHInnuv62DpMHeaUMP8QR//7LU0+16rrsfg9LI/ADJFUcrUNV4NFjtU1XtgBAgIBABDyI8aJUuHytgAAAAAAAAAA",{"encoding":"base64","preflightCommitment":"processed"}],"id":"61e95c87-2bdd-4ade-8cb7-ad5e7c7cf229"}"#;
#[cfg(test)]
pub(crate) const SEND_ZERO_AMOUNT: &str = r#"{"jsonrpc":"2.0","error":{"code":-32002,"message":"Transaction simulation failed: Error processing Instruction 0: custom program error: 0x1770","data":{"accounts":null,"err":{"InstructionError":[0,{"Custom":6000}]},"fee":5000,"innerInstructions":null,"loadedAccountsDataSize":203593,"loadedAddresses":null,"logs":["Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 invoke [1]","Program log: Instruction: Deposit","Program log: Instruction: Deposit","Program log: AnchorError thrown in programs/vault/src/lib.rs:20. Error Code: ZeroAmount. Error Number: 6000. Error Message: deposit amount must be greater than zero.","Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 consumed 4340 of 200000 compute units","Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 failed: custom program error: 0x1770"],"postBalances":null,"postTokenBalances":null,"preBalances":null,"preTokenBalances":null,"replacementBlockhash":null,"returnData":null,"unitsConsumed":4340}},"id":"61e95c87-2bdd-4ade-8cb7-ad5e7c7cf229"}"#;

// A direct simulateTransaction reports the same evidence one envelope out,
// under `result.value`, so the parser has to read both.
#[cfg(test)]
pub(crate) const SEND_INSUFFICIENT_FUNDS: &str = r#"{"jsonrpc":"2.0","error":{"code":-32002,"message":"Transaction simulation failed: Error processing Instruction 0: custom program error: 0x1772","data":{"accounts":null,"err":{"InstructionError":[0,{"Custom":6002}]},"fee":5000,"innerInstructions":null,"loadedAccountsDataSize":203593,"loadedAddresses":null,"logs":["Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 invoke [1]","Program log: Instruction: Withdraw","Program log: Instruction: Withdraw","Program log: AnchorError thrown in programs/vault/src/lib.rs:32. Error Code: InsufficientFunds. Error Number: 6002. Error Message: vault balance is lower than the requested amount.","Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 consumed 4367 of 200000 compute units","Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 failed: custom program error: 0x1772"],"postBalances":null,"postTokenBalances":null,"preBalances":null,"preTokenBalances":null,"replacementBlockhash":null,"returnData":null,"unitsConsumed":4367}},"id":"f8a857b0-51e4-47cb-bc91-97ad289deb45"}"#;

#[cfg(test)]
pub(crate) const SEND_NOT_INITIALIZED: &str = r#"{"jsonrpc":"2.0","error":{"code":-32002,"message":"Transaction simulation failed: Error processing Instruction 0: custom program error: 0xbc4","data":{"accounts":null,"err":{"InstructionError":[0,{"Custom":3012}]},"fee":5000,"innerInstructions":null,"loadedAccountsDataSize":203481,"loadedAddresses":null,"logs":["Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 invoke [1]","Program log: Instruction: Deposit","Program log: AnchorError caused by account: vault. Error Code: AccountNotInitialized. Error Number: 3012. Error Message: The program expected this account to be already initialized.","Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 consumed 2471 of 200000 compute units","Program 2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5 failed: custom program error: 0xbc4"],"postBalances":null,"postTokenBalances":null,"preBalances":null,"preTokenBalances":null,"replacementBlockhash":null,"returnData":null,"unitsConsumed":2471}},"id":"915c2c10-aca1-4525-aa53-3d11dc244d59"}"#;

#[cfg(test)]
pub(crate) const SIMULATE: &str = r#"{"jsonrpc":"2.0","result":{"context":{"slot":42},"value":{"accounts":null,"err":{"InstructionError":[0,{"Custom":6002}]},"logs":["Program Vau1t invoke [1]","Program log: Instruction: Withdraw","Program Vau1t failed: custom program error: 0x1772"],"unitsConsumed":4367,"fee":5000}},"id":1}"#;

// Hand-written, not captured: a signature that does not verify is rejected
// before anything executes, so there is no simulation result at all.
#[cfg(test)]
pub(crate) const SIG_VERIFY: &str =
    r#"{"jsonrpc":"2.0","error":{"code":-32003,"message":"Transaction signature verification failure"},"id":1}"#;

#[cfg(test)]
pub(crate) const BARE_REQUEST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"sendTransaction","params":[]}"#;

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Read, Write};

    use serde_json::{Value, json};

    use crate::app::solana;

    #[test]
    fn both_rpc_envelopes_yield_the_same_evidence() {
        let send =
            super::capture(super::SEND_REQUEST.as_bytes(), super::SEND_ZERO_AMOUNT.as_bytes()).expect("captured");
        assert_eq!(send.err.as_ref().unwrap()["InstructionError"][1]["Custom"], 6000);
        assert_eq!(send.cu, Some(4340));
        assert_eq!(send.fee, Some(5000));
        assert_eq!(send.logs.as_deref().map(<[String]>::len), Some(6));
        assert!(send.rpc_error.is_some(), "the top-level error is kept too");
        assert_eq!(
            send.transaction.as_ref().map(|(_, encoding)| encoding.as_str()),
            Some("base64")
        );

        let simulated = super::capture(super::SEND_REQUEST.as_bytes(), super::SIMULATE.as_bytes()).expect("captured");
        assert_eq!(simulated.err.as_ref().unwrap()["InstructionError"][1]["Custom"], 6002);
        assert_eq!(simulated.cu, Some(4367));
        assert_eq!(simulated.logs.as_deref().map(<[String]>::len), Some(3));
        assert!(
            simulated.rpc_error.is_none(),
            "a simulate that reports an error is still a successful call"
        );
    }

    #[test]
    fn a_failure_before_execution_claims_no_logs_or_compute() {
        let capture = super::capture(super::BARE_REQUEST.as_bytes(), super::SIG_VERIFY.as_bytes()).expect("captured");
        assert!(capture.logs.is_none(), "absent, not empty");
        assert_eq!(capture.cu, None, "nothing ran, so nothing was measured");
        assert_eq!(capture.err, None);
        assert_eq!(capture.rpc_error.as_ref().unwrap()["code"], -32003);
        assert!(capture.transaction.is_none());

        // calls that did not fail, and methods we do not care about, are not kept
        let ok = r#"{"jsonrpc":"2.0","result":"3Zx1","id":1}"#;
        assert!(super::capture(super::BARE_REQUEST.as_bytes(), ok.as_bytes()).is_none());
        let other = r#"{"jsonrpc":"2.0","id":1,"method":"getBalance","params":[]}"#;
        assert!(super::capture(other.as_bytes(), super::SIG_VERIFY.as_bytes()).is_none());
    }

    /// A stand-in validator: accounts for a snapshot, `reply` to any other
    /// method. Also returns the methods it was asked for, in order.
    pub(crate) fn validator(
        reply: impl Fn(&str) -> String + Send + 'static,
    ) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        let upstream = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = upstream.local_addr().expect("addr").port();
        let asked: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
        let log = std::sync::Arc::clone(&asked);
        std::thread::spawn(move || {
            for stream in upstream.incoming() {
                let Ok(mut stream) = stream else { continue };
                // Drain the request before replying: closing a socket with
                // unread bytes still in it resets the connection.
                let mut reader = std::io::BufReader::new(stream.try_clone().expect("clone"));
                let Some((_, length)) = super::read_head(&mut reader) else {
                    continue;
                };
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let request: Value = serde_json::from_slice(&body).expect("json");
                let method = request["method"].as_str().unwrap_or_default().to_string();
                let accounts = request["params"][0].as_array().map_or(0, Vec::len);
                let wallet =
                    json!({"lamports": 7, "owner": solana::SYSTEM, "executable": false, "data": ["", "base64"]});
                let reply = match method.as_str() {
                    "getMultipleAccounts" => json!({"result": {"value": vec![wallet; accounts]}}).to_string(),
                    method => reply(method),
                };
                log.lock().expect("log").push(method);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    reply.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.flush();
            }
        });
        (port, asked)
    }

    fn send(tap: &super::Tap) -> Value {
        let mut response = ureq::post(tap.url())
            .header("Content-Type", "application/json")
            .send(super::SEND_REQUEST)
            .expect("forwarded");
        let status = response.status().as_u16();
        let text = response.body_mut().read_to_string().expect("body");
        serde_json::from_str(&text).unwrap_or_else(|err| panic!("status {status}, body {text:?}: {err}"))
    }

    #[test]
    fn the_tap_forwards_and_records() {
        let (port, asked) = validator(|_| super::SEND_ZERO_AMOUNT.to_string());
        let tap = super::Tap::start(&format!("http://127.0.0.1:{port}"), &format!("127.0.0.1:{port}")).expect("tap");
        assert_eq!(
            send(&tap)["error"]["data"]["unitsConsumed"],
            4340,
            "the reply reaches the caller unchanged"
        );
        match tap.record().sent.as_slice() {
            [super::Sent::Refused { capture, replay }] => {
                assert_eq!(capture.cu, Some(4340));
                assert!(replay.is_some(), "with the accounts it ran against");
            }
            other => panic!("{} recorded", other.len()),
        }
        assert_eq!(
            *asked.lock().unwrap(),
            ["getMultipleAccounts", "sendTransaction"],
            "the accounts are read before the transaction can change them"
        );
    }

    #[test]
    fn only_a_call_to_the_loader_is_a_deploy() {
        let calling = |program: usize| solana::Message {
            json: json!({
                "accountKeys": ["8AHgtTzhTFTnudNrnggxqGNa86HgS7VLR6zoWVtvc1z8", super::UPGRADEABLE_LOADER],
                "instructions": [{"programIdIndex": program, "accounts": [1], "data": ""}],
            }),
            accounts_complete: true,
        };
        assert!(super::is_deploy(&calling(1)));
        assert!(!super::is_deploy(&calling(0)), "it only names the loader");
    }

    #[test]
    fn a_transaction_that_landed_is_recorded_too() {
        let (port, _) = validator(|_| r#"{"jsonrpc":"2.0","result":"3Zx1","id":1}"#.to_string());
        let tap = super::Tap::start(&format!("http://127.0.0.1:{port}"), &format!("127.0.0.1:{port}")).expect("tap");
        send(&tap);
        assert!(matches!(tap.record().sent.as_slice(), [super::Sent::Landed { signature, .. }] if signature == "3Zx1"));
    }
}
