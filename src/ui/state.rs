use std::collections::HashSet;
use std::time::Instant;

use ratatui::layout::{Position, Rect};
use ratatui::widgets::ListState;

use crate::app::solana::{self, AccountInfo, Entry, Kind, Tx};
use crate::app::what_if::{Lab, Recording, Trial, reason};

const ANIM_SECS: f64 = 0.45;

fn ease(since: Instant) -> f64 {
    if cfg!(test) {
        return 1.0;
    }
    let t = (since.elapsed().as_secs_f64() / ANIM_SECS).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

pub const BUILTIN: [&str; 4] = ["mainnet", "devnet", "testnet", "localnet"];

/// Built-in clusters, then the named endpoints from `panic rpc add`.
pub fn clusters() -> Vec<String> {
    let custom = crate::workspace::global("rpc").into_iter().map(|(name, _)| name);
    let mut all: Vec<String> = BUILTIN.iter().map(|c| c.to_string()).collect();
    all.extend(custom.filter(|name| !BUILTIN.contains(&name.as_str())));
    all
}

#[derive(Clone, PartialEq)]
pub enum Click {
    Workspace(Screen),
    Entry(usize),
    Back,
    ClusterMenu,
    Cluster(String),
    Explorer,
    Row(usize),
    Inspect(String),
}

pub struct Hit {
    pub area: Rect,
    pub click: Click,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Screen {
    Overview,
    Execution,
    Invocation,
    Accounts,
    Flow,
    StateDiff,
    Logs,
    Info,
    Data,
    Raw,
    WhatIf,
}

impl Screen {
    pub const TX: [Screen; 7] = [
        Screen::Overview,
        Screen::Execution,
        Screen::Accounts,
        Screen::Flow,
        Screen::StateDiff,
        Screen::Logs,
        Screen::Raw,
    ];
    pub const ACCOUNT: [Screen; 3] = [Screen::Info, Screen::Data, Screen::Raw];

    pub fn title(&self) -> &'static str {
        match self {
            Screen::Overview => "Overview",
            Screen::Execution => "Execution",
            Screen::Invocation => "Instruction",
            Screen::Accounts => "Accounts",
            Screen::Flow => "Value Flow",
            Screen::StateDiff => "State Diff",
            Screen::Logs => "Logs",
            Screen::Info => "Info",
            Screen::Data => "Data",
            Screen::Raw => "Raw",
            Screen::WhatIf => "What if",
        }
    }

    pub fn for_kind(kind: Kind) -> &'static [Screen] {
        match kind {
            Kind::Tx => &Screen::TX,
            Kind::Account => &Screen::ACCOUNT,
        }
    }

    pub fn hub(kind: Kind) -> Screen {
        match kind {
            Kind::Tx => Screen::Overview,
            Kind::Account => Screen::Info,
        }
    }
}

pub enum Mode {
    Normal,
    Search,
    Open(String),
    Help,
    /// The one-time "enable AI export?" question.
    AiSetup,
    /// Copy the diagnosis, or open it in the agent.
    Ai,
    /// Typing a what-if edit.
    Edit(String),
}

/// The what-if screen: a recorded transaction and the edits tried on it.
pub struct WhatIf {
    /// The transaction's own key.
    pub key: String,
    lab: Lab,
    /// Why it fails with nothing edited. None: it passes.
    pub unchanged: Option<String>,
    /// Whether the unedited replay ends the way the test did.
    pub faithful: bool,
    /// Typed edits, newest first.
    pub typed: Vec<Trial>,
    pub sweep: Vec<Trial>,
    pub show_rejected: bool,
    /// The row to come back to from a result.
    selected: usize,
}

pub enum WhatIfRow<'a> {
    Trial(&'a Trial),
    /// The fold over this many rejected cases.
    Rejected(usize),
}

impl WhatIf {
    /// Typed edits, what succeeds, then the rest folded away.
    pub fn rows(&self) -> Vec<WhatIfRow<'_>> {
        let (rejected, succeeded): (Vec<_>, Vec<_>) = self.sweep.iter().partition(|trial| trial.rejected.is_some());
        let count = rejected.len();
        let shown = if self.show_rejected { rejected } else { Vec::new() };
        let listed = self.typed.iter().chain(succeeded).map(WhatIfRow::Trial);
        listed
            .chain((count > 0).then_some(WhatIfRow::Rejected(count)))
            .chain(shown.into_iter().map(WhatIfRow::Trial))
            .collect()
    }
}

pub struct Location {
    pub kind: Kind,
    pub key: String,
    pub screen: Screen,
}

pub struct App {
    pub cluster: String,
    pub tx: Option<Tx>,
    pub screen: Screen,
    pub kind: Kind,
    pub entries: Vec<Entry>,
    pub entry_index: usize,
    pub node_index: Option<usize>,
    pub section_columns: usize,
    pub stack: Vec<Location>,
    pub focus_nav: bool,
    pub list: ListState,
    pub collapsed: HashSet<usize>,

    pub mode: Mode,
    pub search: String,
    pub message: String,
    pub scroll: usize,
    pub quit: bool,
    pub account: Option<AccountInfo>,
    /// What the test run recorded, for what-if.
    pub recording: Recording,
    pub what_if: Option<WhatIf>,
    pub cluster_button: Rect,
    pub cluster_menu: bool,
    pub cluster_index: usize,
    pub hits: Vec<Hit>,
    /// When the current screen appeared; drives the grow-in animation.
    pub shown_at: Instant,
    /// When the current tx or account was loaded; drives load-only animations.
    pub loaded_at: Instant,
}

impl App {
    pub fn new(cluster: String) -> Self {
        App {
            entries: solana::entries(&cluster),
            cluster,
            tx: None,
            screen: Screen::Overview,
            kind: Kind::Tx,
            entry_index: 0,
            node_index: None,
            section_columns: 3,
            stack: Vec::new(),
            // Nothing is open yet, so start in the history; opening anything moves focus to it.
            focus_nav: true,
            list: ListState::default(),
            collapsed: HashSet::new(),
            mode: Mode::Normal,
            search: String::new(),
            message: String::new(),
            scroll: 0,
            quit: false,
            account: None,
            recording: Recording::default(),
            what_if: None,
            cluster_button: Rect::new(0, 0, 0, 0),
            cluster_menu: false,
            cluster_index: 0,
            hits: Vec::new(),
            shown_at: Instant::now(),
            loaded_at: Instant::now(),
        }
    }

    pub fn open(&mut self, input: &str) {
        if solana::is_signature(input) {
            self.open_transaction(input);
        } else {
            self.open_account(input);
        }
    }

    fn push_location(&mut self, next_key: &str) {
        let Some(key) = self.loaded_key() else { return };
        if key == next_key {
            return;
        }
        self.stack.push(Location {
            kind: self.kind,
            key,
            screen: self.screen,
        });
    }

    pub fn drill_into_account(&mut self, pubkey: &str) {
        self.push_location(pubkey);
        self.load_account(pubkey);
    }

    fn pop_location(&mut self) -> bool {
        let Some(location) = self.stack.pop() else { return false };
        let in_memory = match location.kind {
            Kind::Tx => self.tx().is_some_and(|tx| tx.signature == location.key),
            Kind::Account => self.account.as_ref().is_some_and(|a| a.key == location.key),
        };
        if in_memory {
            self.kind = location.kind;
            self.message.clear();
        } else {
            self.load(location.kind, &location.key);
        }
        if self.message.is_empty() {
            self.goto(location.screen);
        }
        true
    }

    pub fn open_transaction(&mut self, signature: &str) {
        self.stack.clear();
        self.load_transaction(signature);
    }

    pub fn open_account(&mut self, pubkey: &str) {
        self.stack.clear();
        self.load_account(pubkey);
    }

    pub fn load(&mut self, kind: Kind, key: &str) {
        match kind {
            Kind::Tx => self.load_transaction(key),
            Kind::Account => self.load_account(key),
        }
    }

    fn load_transaction(&mut self, signature: &str) {
        match solana::fetch(&self.cluster, signature) {
            Ok(value) => {
                // As this transaction found them, not as they are now.
                let recorded = self.recording.accounts(signature);
                let accounts = recorded.unwrap_or_else(|| value["patp"]["accounts"].clone());
                solana::show_accounts((self.cluster.clone(), accounts));
                self.tx = Some(crate::ai::analyze(signature, &self.cluster, &value));
                self.loaded_at = Instant::now();
                self.collapsed.clear();
                self.kind = Kind::Tx;
                self.focus_nav = false;
                self.node_index = self.tx().and_then(|tx| tx.failed_node);
                self.goto(Screen::Overview);
                self.focus_failure();
                self.refresh_history();
                self.message.clear();
            }
            Err(err) => self.message = format!("{signature}: {err}"),
        }
    }

    fn load_account(&mut self, pubkey: &str) {
        // Opened on its own rather than from a transaction.
        if self.stack.is_empty() {
            solana::show_accounts(Default::default());
        }
        match solana::fetch_account(&self.cluster, pubkey) {
            Ok(value) => {
                self.account = Some(solana::parse_account(pubkey, &value));
                self.loaded_at = Instant::now();
                self.kind = Kind::Account;
                self.focus_nav = false;
                self.goto(Screen::Info);
                self.refresh_history();
                self.message.clear();
            }
            Err(err) => self.message = format!("{pubkey}: {err}"),
        }
    }

    /// Whether `w` has something to open for what is loaded.
    pub fn can_what_if(&self) -> bool {
        let Some(key) = self.loaded_key().filter(|_| self.kind == Kind::Tx) else {
            return false;
        };
        self.recording.contains(&key)
    }

    pub fn open_what_if(&mut self) {
        if !self.can_what_if() {
            self.message = "what if needs a transaction from this session's `panic test`, sent to a validator and \
                            without address lookup tables"
                .to_string();
            return;
        }
        let Some(tx) = self.tx() else { return };
        let key = tx.signature.clone();
        if self.what_if.as_ref().is_none_or(|what_if| what_if.key != key) {
            let opened = self.recording.lab(&self.cluster, &key).and_then(|lab| {
                let unchanged = lab.attempt(String::new())?;
                let refused = |text: &String, err| Trial {
                    text: text.clone(),
                    rejected: Some(err),
                };
                let sweep = lab.sweep().into_iter();
                let sweep = sweep.map(|text| lab.attempt(text.clone()).unwrap_or_else(|err| refused(&text, err)));
                Ok(WhatIf {
                    sweep: sweep.collect(),
                    faithful: unchanged.rejected.as_deref().unwrap_or_default() == reason(tx),
                    unchanged: unchanged.rejected,
                    key,
                    lab,
                    typed: Vec::new(),
                    show_rejected: false,
                    selected: 0,
                })
            });
            match opened {
                Ok(what_if) => self.what_if = Some(what_if),
                Err(err) => {
                    self.message = format!("what if: {err}");
                    return;
                }
            }
        }
        self.focus_nav = false;
        self.goto(Screen::WhatIf);
    }

    /// The selected edit's text, to start typing from.
    pub fn selected_edit(&self) -> String {
        let rows = self.what_if.as_ref().map(WhatIf::rows).unwrap_or_default();
        match rows.get(self.selected_row()) {
            Some(WhatIfRow::Trial(trial)) => trial.text.clone(),
            _ => String::new(),
        }
    }

    /// Tries a typed edit. One that makes no sense stays in the prompt.
    pub fn try_edit(&mut self, text: String) {
        if text.is_empty() {
            self.mode = Mode::Normal;
            return;
        }
        let Some(what_if) = &mut self.what_if else { return };
        match what_if.lab.attempt(text) {
            Ok(trial) => {
                what_if.typed.retain(|seen| seen.text != trial.text);
                what_if.typed.insert(0, trial);
                self.mode = Mode::Normal;
                self.message.clear();
                self.list.select(Some(0));
            }
            Err(err) => self.message = err,
        }
    }

    /// Opens the selected result as a transaction, or unfolds the rejected ones.
    pub fn open_trial(&mut self) {
        let selected = self.selected_row();
        let Some(what_if) = &mut self.what_if else { return };
        what_if.selected = selected;
        let text = match what_if.rows().get(selected) {
            Some(WhatIfRow::Trial(trial)) => trial.text.clone(),
            Some(WhatIfRow::Rejected(_)) => {
                what_if.show_rejected = !what_if.show_rejected;
                return;
            }
            None => return,
        };
        match what_if.lab.open(&text) {
            Ok(result) => {
                self.push_location(&result.signature);
                self.load_transaction(&result.signature);
            }
            Err(err) => self.message = err,
        }
    }

    pub fn refresh_history(&mut self) {
        self.entries = solana::entries(&self.cluster);
        if let Some(index) = self
            .loaded_key()
            .and_then(|key| self.entries.iter().position(|e| e.key == key))
        {
            self.entry_index = index;
        }
    }

    pub fn loaded_key(&self) -> Option<String> {
        match self.kind {
            Kind::Tx => self.tx().map(|tx| tx.signature.clone()),
            Kind::Account => self.account.as_ref().map(|a| a.key.clone()),
        }
    }

    pub fn step_cluster(&mut self, delta: isize) {
        let clusters = clusters();
        let current = clusters.iter().position(|c| *c == self.cluster).unwrap_or(0) as isize;
        let next = (current + delta).rem_euclid(clusters.len() as isize) as usize;
        self.set_cluster(&clusters[next]);
    }

    pub fn toggle_cluster_menu(&mut self) {
        self.cluster_menu = !self.cluster_menu;
        self.cluster_index = clusters().iter().position(|c| *c == self.cluster).unwrap_or(0);
    }

    pub fn set_cluster(&mut self, cluster: &str) {
        self.cluster_menu = false;
        if self.cluster == cluster {
            return;
        }
        self.cluster = cluster.to_string();
        self.message.clear();
        self.refresh_history();
        if let Some(key) = self.loaded_key() {
            self.load(self.kind, &key);
        }
    }

    pub fn explorer_target(&self) -> Option<(String, String)> {
        let kind = if self.kind == Kind::Tx { "tx" } else { "address" };
        self.loaded_key().map(|key| (kind.to_string(), key))
    }

    pub fn open_in_explorer(&mut self) {
        let Some((kind, key)) = self.explorer_target() else {
            self.message = "nothing loaded to open in explorer".to_string();
            return;
        };
        let url = solana::explorer_url(&self.cluster, &kind, &key);
        // rundll32, not `cmd /c start`: cmd would split the URL at `&`.
        let mut opener = match std::env::consts::OS {
            "macos" => std::process::Command::new("open"),
            "windows" => {
                let mut command = std::process::Command::new("rundll32");
                command.arg("url.dll,FileProtocolHandler");
                command
            }
            _ => std::process::Command::new("xdg-open"),
        };
        match opener.arg(&url).spawn() {
            Ok(_) => self.message = format!("opened {url}"),
            Err(err) => self.message = format!("{err}: {url}"),
        }
    }

    pub fn click(&mut self, column: u16, row: u16) {
        let hit = self
            .hits
            .iter()
            .rev()
            .find(|hit| hit.area.contains(Position::new(column, row)))
            .map(|hit| hit.click.clone());
        match hit {
            Some(Click::Workspace(screen)) => {
                self.goto(screen);
                self.focus_nav = true;
            }
            Some(Click::Back) => self.back_to_entities(),
            Some(Click::ClusterMenu) => self.toggle_cluster_menu(),
            Some(Click::Cluster(cluster)) => self.set_cluster(&cluster),
            Some(Click::Explorer) => self.open_in_explorer(),
            Some(Click::Row(index)) => {
                self.focus_nav = false;
                self.list.select(Some(index));
                if self.screen == Screen::hub(self.kind) {
                    self.open_section();
                }
            }
            Some(Click::Entry(index)) => {
                self.entry_index = index;
                self.open_entry(index);
            }
            Some(Click::Inspect(key)) => self.drill_into_account(&key),
            None => self.cluster_menu = false,
        }
    }

    pub fn push_hit(&mut self, area: Rect, click: Click) {
        self.hits.push(Hit { area, click });
    }

    pub fn goto(&mut self, screen: Screen) {
        let keep_node = screen == Screen::Execution && self.screen == Screen::Invocation;
        self.screen = screen;
        if !keep_node {
            self.list.select(None);
        }
        self.scroll = 0;
        self.shown_at = Instant::now();
    }

    /// Ease-out progress since the current screen appeared, 0.0 → 1.0.
    pub fn anim(&self) -> f64 {
        ease(self.shown_at)
    }

    /// Ease-out progress since the current tx or account loaded, 0.0 → 1.0.
    pub fn load_anim(&self) -> f64 {
        ease(self.loaded_at)
    }

    pub fn animating(&self) -> bool {
        self.anim() < 1.0 || self.load_anim() < 1.0
    }

    pub fn back(&mut self) -> bool {
        let hub = Screen::hub(self.kind);
        if self.screen == Screen::Invocation {
            self.goto(Screen::Execution);
            return true;
        }
        if self.screen != hub {
            self.goto(hub);
            return true;
        }
        self.pop_location()
    }

    pub fn sections(&self) -> Vec<(Screen, String, String)> {
        let hub = Screen::hub(self.kind);
        self.screens()
            .iter()
            .filter(|screen| **screen != hub)
            .map(|screen| {
                let (headline, detail) = self.section_summary(*screen);
                (*screen, headline, detail)
            })
            .collect()
    }

    fn section_summary(&self, screen: Screen) -> (String, String) {
        if self.kind == Kind::Account {
            let Some(account) = self.account.as_ref() else {
                return (String::new(), String::new());
            };
            return match screen {
                Screen::Data => (
                    format!("{} B", account.data.len()),
                    match solana::decode_account(account) {
                        Some((layout, fields)) => format!("{layout}, {} fields", fields.len()),
                        None => "no decoder".to_string(),
                    },
                ),
                Screen::Raw => ("JSON".to_string(), "cached response".to_string()),
                _ => (String::new(), String::new()),
            };
        }
        let Some(tx) = self.tx() else {
            return (String::new(), String::new());
        };
        match screen {
            Screen::Execution => (
                format!("{} calls", tx.nodes.len()),
                match tx.failed_node.map(|i| tx.nodes[i].path.clone()) {
                    Some(path) => format!("failed at {path}"),
                    None => format!("{} top level", tx.nodes.iter().filter(|n| n.depth == 0).count()),
                },
            ),
            Screen::Accounts => (
                format!("{}", tx.accounts.len()),
                format!(
                    "{} writable · {} signer",
                    tx.accounts.iter().filter(|a| a.writable).count(),
                    tx.accounts.iter().filter(|a| a.signer).count()
                ),
            ),
            Screen::Flow => {
                let transfers = solana::transfers(tx);
                match transfers.first() {
                    Some(first) => (
                        format!("{} transfers", transfers.len()),
                        format!("{} {}", first.kind, first.unit),
                    ),
                    None => ("none".to_string(), "no decodable transfers".to_string()),
                }
            }
            Screen::StateDiff => {
                let net: f64 = tx
                    .balances
                    .iter()
                    .filter(|b| b.label == "SOL")
                    .map(|b| b.after - b.before)
                    .sum();
                (format!("{} changes", tx.balances.len()), format!("net {net:+.6} SOL"))
            }
            Screen::Logs => (
                format!("{} lines", tx.logs.len()),
                format!(
                    "{} program invocations",
                    tx.logs.iter().filter(|l| l.contains(" invoke [")).count()
                ),
            ),
            Screen::Raw => ("JSON".to_string(), "cached response".to_string()),
            _ => (String::new(), String::new()),
        }
    }

    pub fn open_section(&mut self) {
        let sections = self.sections();
        if let Some(screen) = sections.get(self.selected_row()).map(|(screen, _, _)| *screen) {
            self.goto(screen);
        }
    }

    pub fn back_to_entities(&mut self) {
        self.focus_nav = true;
        self.stack.clear();
    }

    pub fn screens(&self) -> &'static [Screen] {
        Screen::for_kind(self.kind)
    }

    pub fn screen_index(&self) -> usize {
        let screen = match self.screen {
            Screen::Invocation => Screen::Execution,
            other => other,
        };
        self.screens().iter().position(|s| *s == screen).unwrap_or(0)
    }

    pub fn cycle_screen(&mut self, delta: isize) {
        let screens = self.screens();
        let next = (self.screen_index() as isize + delta).rem_euclid(screens.len() as isize) as usize;
        self.goto(screens[next]);
    }

    pub fn open_entry(&mut self, index: usize) {
        let Some(entry) = self.entries.get(index) else { return };
        self.entry_index = index;
        let (kind, key) = (entry.kind, entry.key.clone());
        self.stack.clear();
        self.load(kind, &key);
    }

    pub fn parent_node(&self, index: usize) -> Option<usize> {
        self.tx()?.ancestors(index).iter().rev().nth(1).copied()
    }

    pub fn default_row(&self) -> usize {
        match (self.screen, self.tx()) {
            (Screen::Execution, Some(tx)) => tx
                .failed_node
                .and_then(|failed| self.visible_nodes().iter().position(|&i| i == failed))
                .unwrap_or(0),
            (Screen::WhatIf, _) => self.what_if.as_ref().map_or(0, |what_if| what_if.selected),
            _ => 0,
        }
    }

    pub fn selected_row(&self) -> usize {
        self.list.selected().unwrap_or_else(|| self.default_row())
    }

    pub fn focus_failure(&mut self) {
        let Some(tx) = self.tx() else { return };
        let Some(failed) = tx.failed_node else { return };
        for ancestor in tx.failure_path() {
            self.collapsed.remove(&ancestor);
        }
        if self.screen == Screen::Execution {
            let row = self.visible_nodes().iter().position(|&i| i == failed);
            self.list.select(row);
        }
    }

    pub fn failure_path(&self) -> Vec<usize> {
        self.tx().map(Tx::failure_path).unwrap_or_default()
    }

    pub fn visible_nodes(&self) -> Vec<usize> {
        let Some(tx) = &self.tx else { return Vec::new() };
        let mut visible = Vec::new();
        let mut hidden_below: Option<usize> = None;
        for (i, node) in tx.nodes.iter().enumerate() {
            match hidden_below {
                Some(depth) if node.depth > depth => continue,
                _ => hidden_below = None,
            }
            visible.push(i);
            if self.collapsed.contains(&i) {
                hidden_below = Some(node.depth);
            }
        }
        visible
    }

    pub fn selected_account(&self) -> Option<String> {
        let row = self.selected_row();
        match self.screen {
            Screen::Accounts => {
                let index = *self.account_rows().get(row)?;
                self.tx().map(|tx| tx.accounts[index].key.clone())
            }
            Screen::Invocation => {
                let node = self.node_index?;
                let tx = self.tx()?;
                tx.nodes[node].accounts.get(row).map(|a| a.key.clone())
            }
            _ => None,
        }
    }

    pub fn selected_transfer_node(&self) -> Option<usize> {
        let transfers = solana::transfers(self.tx()?);
        transfers.get(self.selected_row()).map(|t| t.node)
    }

    pub fn inspect_invocation(&mut self) {
        let Some(node) = self.selected_node() else { return };
        self.node_index = Some(node);
        self.goto(Screen::Invocation);
    }

    pub fn selected_node(&self) -> Option<usize> {
        let visible = self.visible_nodes();
        visible
            .get(self.selected_row().min(visible.len().saturating_sub(1)))
            .copied()
    }

    pub fn tx(&self) -> Option<&Tx> {
        self.tx.as_ref()
    }

    pub fn matches(&self, text: &str) -> bool {
        self.search.is_empty() || text.to_lowercase().contains(&self.search.to_lowercase())
    }

    fn filtered<T>(items: &[T], hit: impl Fn(&T) -> bool) -> Vec<usize> {
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| hit(item))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn account_rows(&self) -> Vec<usize> {
        let accounts = self.tx().map_or(&[][..], |tx| &tx.accounts);
        Self::filtered(accounts, |a| self.matches(&a.key) || self.matches(a.role()))
    }

    pub fn balance_rows(&self) -> Vec<usize> {
        let balances = self.tx().map_or(&[][..], |tx| &tx.balances);
        Self::filtered(balances, |b| self.matches(&b.key) || self.matches(&b.label))
    }

    pub fn log_rows(&self) -> Vec<usize> {
        let logs = self.tx().map_or(&[][..], |tx| &tx.logs);
        Self::filtered(logs, |line| self.matches(line))
    }

    pub fn node_matches(&self, index: usize) -> bool {
        self.tx()
            .map(|tx| &tx.nodes[index])
            .is_some_and(|n| self.matches(&n.label) || self.matches(&n.program) || self.matches(&n.path))
    }

    pub fn rows(&self) -> usize {
        match self.screen {
            Screen::Overview | Screen::Info => self.sections().len(),
            Screen::Execution => self.visible_nodes().len(),
            Screen::Flow => self.tx().map(solana::transfers).unwrap_or_default().len(),
            Screen::Invocation => self
                .node_index
                .and_then(|i| self.tx().map(|tx| tx.nodes[i].accounts.len()))
                .unwrap_or(0),
            Screen::Accounts => self.account_rows().len(),
            Screen::StateDiff => self.balance_rows().len(),
            Screen::Logs => self.log_rows().len(),
            Screen::WhatIf => self.what_if.as_ref().map_or(0, |what_if| what_if.rows().len()),
            Screen::Raw | Screen::Data => 0,
        }
    }

    pub fn match_count(&self) -> usize {
        match self.screen {
            Screen::Execution | Screen::Overview => {
                self.visible_nodes().iter().filter(|&&i| self.node_matches(i)).count()
            }
            _ => self.rows(),
        }
    }

    pub fn jump_to_match(&mut self) {
        if self.search.is_empty() {
            return;
        }
        let visible = self.visible_nodes();
        let start = self.selected_row();
        let hit = (1..=visible.len())
            .map(|offset| (start + offset) % visible.len().max(1))
            .find(|&i| visible.get(i).is_some_and(|&n| self.node_matches(n)));
        if let Some(i) = hit {
            self.list.select(Some(i));
        }
    }
}
