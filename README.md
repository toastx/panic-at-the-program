# panic at the program

A terminal debugger for Solana transactions. Paste a signature, see why it failed.

Explorers show you *what* happened. `panic` tries to tell you *why*: it decodes the error, names the instruction from program logs, chains your local IDLs to decode instructions and accounts, validates accounts against derived PDAs and token constraints, and runs heuristics that suggest a fix for common failures.

### Overview
![Overview](images/image.png)


## Install

macOS / Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/toastx/panic-at-the-program/master/install.sh | sh
```

Windows (PowerShell):

```powershell
irm https://raw.githubusercontent.com/toastx/panic-at-the-program/master/install.ps1 | iex
```
### From source

```sh
cargo install --git https://github.com/toastx/panic-at-the-program
# or, from a clone
cargo install --path .
```

## Usage

```sh
panic                          # open the TUI on devnet
panic <signature>              # open a transaction
panic <pubkey>                 # open an account
panic <signature|pubkey> mainnet   # pick a cluster (mainnet, devnet, testnet, localnet, or a custom name)
panic test                     # run the project's test suite and open its latest failure
panic test --verbose           # same, streaming the suite's output; Enter opens the failure
```

### From the test suite

`panic test` finds the suite (`Anchor.toml` → `anchor test`, otherwise `cargo test`), runs it, and opens the TUI on its latest failed transaction, or the latest one when everything passed. When a test fails though every transaction passed, its output stays on screen until you press Enter. While it runs, a progress screen shows each step, live pass/fail counts and the latest output line; `q` aborts. With `--verbose` it shows the full suite output (scroll with ↑↓/PgUp/PgDn, `G` to follow) and waits for Enter before opening the failure. If there is nothing to diagnose, the output and the reason stay on screen and are printed when you quit.

For Anchor it runs `anchor build`, starts `solana-test-validator` with the built programs already loaded, and runs `anchor test --skip-build --skip-deploy --skip-local-validator`. Nothing is deployed, which saves several seconds a run. If `Anchor.toml` has a `pre-deploy` or `post-deploy` hook, the programs are deployed as usual so that the hook runs.

The failed transaction is still on the validator afterwards and opens with its accounts, balances and state diff. The validator is killed when you quit. An already-running localnet is reused instead of starting a second one, and `anchor test` builds and deploys to it.

For `cargo test` suites (litesvm, `solana-program-test`, mollusk) there is no validator: the transaction is rebuilt from the program logs in the test output, under a `tests` cluster. Execution tree, logs and diagnosis work; accounts and balances are empty.

### What if

Press `w` on a transaction from an Anchor test run to rerun it with edited inputs. The program stays the same: only accounts, flags, arguments, the clock and the compute limit change. Everything runs in memory, starting from the accounts as they were just before the test sent the transaction.

panic tries the usual edge cases for you (missing, wrongly owned, unsigned, copied to another address, frozen, zero and max arguments, a year earlier or later, ...) and lists the ones that **still succeed**. Those may be missing checks, or they may be fine: you decide. The rejected ones are folded away underneath. On a failing test the list shows the edits that make it pass.

`Enter` opens a result like any other transaction. `e` edits one yourself; commas combine edits:

| Edit | Meaning |
|------|---------|
| `vault = missing` | the account does not exist |
| `vault = frozen` | a frozen token account |
| `vault.lamports = 0` | also `below-rent` |
| `vault.data.amount = 0` | a field from the IDL, or `amount`, `mint`, `owner` of a token account |
| `vault.data[73] = 0xff00` | raw bytes, for accounts without an IDL |
| `vault.owner = other` | or an address |
| `vault.address = copy` | the same account at another address, or give the address of any account the run used |
| `vault.signer = false` | also `writable` |
| `token_program.executable = false` | a program account that is no program |
| `args.amount = max` | or a number; `args.2.amount` when the second instruction repeats a name |
| `clock = +1y` | also `-30d`, `+2h`, or a unix time; `slot` and `epoch` too |
| `compute = 5000` | the compute unit limit |

Accounts are named as in the IDL; `#3` is the fourth account of the transaction. An edit applies everywhere the transaction uses that account. It works for transactions sent in this session, without address lookup tables. `cargo test` suites send nothing panic can record.

### Custom RPC endpoints

```sh
panic rpc                      # list clusters and their URLs
panic rpc add <name> <url>     # save a custom endpoint
panic rpc rm <name>            # remove it
```

Custom endpoints live in `~/.config/panic/config.toml` and show up in the cluster menu alongside the built-ins.

### AI agent export

The first time the TUI opens, a popup asks once whether to enable AI export; the answer is saved either way in `~/.config/panic/config.toml`. Said no? Press `a` later to turn it on.

```toml
[ai]
enabled = "true"
agent = "claude"
```

```sh
panic ai                       # show the current setting
panic ai on | off              # enable or disable it
panic ai agent codex           # hand diagnoses to a different agent (default: claude)
```

On a transaction, `a` opens a menu:

- `c` copies the diagnosis as markdown — the error and what it means, the notes with their tiers, the failing instruction, the CPI tree with compute units, the failing frame's logs, and the account list. The copy goes through an OSC 52 escape, so it reaches your clipboard over SSH too.
- `o` opens your agent in a new terminal window with that markdown as its opening prompt, in the directory you ran `panic` from. The TUI stays open. tmux, WezTerm, Ghostty, kitty, iTerm and Terminal.app are supported, plus `x-terminal-emulator` / `gnome-terminal` on Linux; anywhere else it copies the diagnosis instead.

### For agents: skill, JSON and MCP

Install the skill so your coding agent (Claude Code, Codex, Cursor, ...) reaches for panic whenever a Solana transaction or test fails, and knows what to do with each `action`:

```sh
npx skills add toastx/panic-at-the-program
```

It lives in [`skills/panic/SKILL.md`](skills/panic/SKILL.md). Agents can also call panic directly instead of reading a pasted export:

```sh
panic diagnose <signature> [cluster] --json    # a failed transaction, as JSON
panic diagnose <signature> [cluster]           # the same, as the AI-export markdown
panic simulate <base64-tx> [cluster]           # an unsent transaction, simulated and diagnosed
panic explain <error>                          # the long-form page, like rustc --explain
panic mcp                                      # an MCP server on stdio
```

```json
{ "status": "failed", "diagnostic": "slippage", "confidence": "high",
  "instruction": "swap", "action": "requote_and_retry", "retryable": true, ... }
```

`action` is what to do next: `retry` (write-lock contention, an expired blockhash), `raise_compute_and_retry`, `requote_and_retry`, `fund_account`, `stop_and_report` (a missing signature), or `fix_transaction`. A simulation that passes returns `"action": "send"`. The output also carries the error, the failing instruction, its accounts with their findings, every note, and the logs of the failing frame.

The MCP server exposes `diagnose_transaction`, `simulate_transaction` and `inspect_account`. Register it with Claude Code:

```sh
claude mcp add panic -- panic mcp
```

or with Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.panic]
command = "panic"
args = ["mcp"]
```

## What you get

A transaction opens into a set of screens: **Overview**, **Execution** (weighted CPI tree with per-frame compute), **Invocation**, **Accounts**, **Flow** (token transfers), **State Diff**, and **Logs** (nested under their invocation frames). Accounts open into **Info**, **Data** (parsed through the IDL when one is found), and **Raw**.

<!-- screenshot: execution / CPI tree -->
![Execution](images/image-1.png)

<!-- screenshot: diagnosis with suggested fix -->
![Dianosis](images/image-2.png)

<!-- screenshot: account data decoded via IDL -->
![Account](images/image-3.png)

## Keys

| Key | Action |
|-----|--------|
| `o` | Open a signature or pubkey |
| `/` then `n` | Search, jump to next match |
| `j` `k` / arrows | Move |
| `h` `l` | Collapse / expand, move between sidebar and screen |
| `Tab` / `Shift+Tab` | Toggle sidebar focus / cycle screens |
| `Enter` | Drill into the selected account, frame, or transfer |
| `b` / `Backspace` | Go back |
| `g` `G` | Top / bottom |
| `c` / `[` `]` | Cluster menu / previous, next cluster |
| `r` | Refetch |
| `x` | Open in explorer |
| `a` | AI export: copy the diagnosis, or open it in your agent |
| `w` | What if: rerun a test's transaction with edited inputs |
| `?` | Help |
| `q` | Quit |

Mouse clicks and scrolling work too.

## Workspace config

Run `panic` inside an Anchor (or any Cargo) project and it finds your IDLs in `target/idl`. Anchor, Shank, and Codama IDLs are supported. To override anything, add a `patp.toml` (or `.patp`) at the project root:

```toml
idl_dir = "target/idl"

[idl]
<program-id> = "path/to/idl.json"

[idl.kind]
<program-id> = "anchor"   # or "shank", "codama"

[errors.<program-id>]
6000 = "VaultLocked"      # name error codes your IDL doesn't
```

`panic` writes detected IDL kinds and unnamed error codes back into this file so you can fill in names later.

## Work in progress
- [ ] **Source Invokation** — invoke panic from the workspace but running tests and reading diagnosis.
- [ ] **Token Registry** — resolve mints to names, symbols, and decimals instead of raw pubkeys.
- [ ] **Program Registry** — known program IDs and their IDLs, so mainnet programs decode without a local workspace.
