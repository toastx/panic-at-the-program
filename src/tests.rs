use crossterm::event::{KeyCode, KeyEvent};
use ratatui::backend::TestBackend;
use ratatui::prelude::*;

use crate::ai;
use crate::app::errors::{self, anchor};
use crate::app::{diagnose, idl, solana, validate};
use crate::on_key;
use crate::suite;
use crate::ui::screens;
use crate::ui::state::{self as app, App, Click, Mode, Screen};
use crate::workspace;
use serde_json::{Value, json};
use solana::Status;

fn transfer_fixture() -> serde_json::Value {
    let mut system = vec![2u8, 0, 0, 0];
    system.extend_from_slice(&1_500_000_000u64.to_le_bytes());
    let mut token = vec![12u8];
    token.extend_from_slice(&2_500_000u64.to_le_bytes());
    token.push(6);
    let system_data = solana::bs58_encode(&system);
    let token_data = solana::bs58_encode(&token);
    json!({"result": {
        "slot": 1u64,
        "meta": {
            "err": null,
            "fee": 5000u64,
            "computeUnitsConsumed": 4000u64,
            "preBalances": [10_000_000_000u64, 0u64],
            "postBalances": [8_500_000_000u64, 1_500_000_000u64],
            "innerInstructions": [],
            "logMessages": [
                "Program 11111111111111111111111111111111 invoke [1]",
                "Program 11111111111111111111111111111111 success",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [1]",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 4000 of 200000 compute units",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success"
            ]
        },
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 1},
            "accountKeys": ["Payer1111aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "Dest2222bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "Mint3333cccccccccccccccccccccccccccccc", "ToknAcct4444dddddddddddddddddddddddddd"],
            "instructions": [
                {"programIdIndex": 0, "accounts": [0, 1], "data": system_data},
                {"programIdIndex": 0, "accounts": [3, 2, 1], "data": token_data}
            ]
        }}
    }})
}

fn constraint_fixture() -> serde_json::Value {
    json!({"result": {
        "slot": 1u64,
        "meta": {
            "err": {"InstructionError": [0, {"Custom": 2006}]},
            "fee": 5000u64,
            "computeUnitsConsumed": 4000u64,
            "preBalances": [10u64],
            "postBalances": [10u64],
            "innerInstructions": [],
            "logMessages": [
                "Program Vau1t11111111111111111111111111111111111 invoke [1]",
                "Program log: Instruction: Withdraw",
                "Program log: AnchorError thrown in programs/vault/src/lib.rs:88. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.",
                "Program log: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.",
                "Program log: Left:",
                "Program log: 3sPq1aBxGv2kkR7ZLczdKJ2w7xkGk4trQJcM3pQWvNnT",
                "Program log: Right:",
                "Program log: 7xKX9mPaRvQw1bNcTzWd4rYfG6hJ8uL2sE5vA3dC9kFq",
                "Program Vau1t11111111111111111111111111111111111 consumed 4000 of 200000 compute units",
                "Program Vau1t11111111111111111111111111111111111 failed: custom program error: 0x7d6"
            ]
        },
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 0},
            "accountKeys": ["Auth1111", "Vau1t111"],
            "instructions": [{"programIdIndex": 0, "accounts": [0, 1], "data": ""}]
        }}
    }})
}

fn account_fixture() -> serde_json::Value {
    let mut data = vec![0u8; 82];
    data[0..4].copy_from_slice(&1u32.to_le_bytes());
    data[36..44].copy_from_slice(&21_000_000_000_000u64.to_le_bytes());
    data[44] = 6;
    data[45] = 1;
    let encoded = solana::base64_encode(&data);
    json!({"result": {"value": {
        "lamports": 2039280u64,
        "owner": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
        "executable": false,
        "rentEpoch": u64::MAX,
        "data": [encoded, "base64"]
    }}})
}

fn fixture() -> serde_json::Value {
    json!({"result": {
        "slot": 312441221u64,
        "meta": {
            "err": {"InstructionError": [0, "Custom"]},
            "fee": 10000,
            "computeUnitsConsumed": 12620,
            "preBalances": [1000000000u64, 0, 0, 0],
            "postBalances": [999990000u64, 0, 0, 0],
            "innerInstructions": [{"index": 0, "instructions": [{"programIdIndex": 3, "accounts": [0, 2], "data": "3Bxs"}]}],
            "logMessages": [
                "Program Vau1t11111111111111111111111111111111111 invoke [1]",
                "Program log: Instruction: Withdraw",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
                "Program log: Instruction: TransferChecked",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA consumed 8420 of 200000 compute units",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA failed: custom program error: 0x1",
                "Program Vau1t11111111111111111111111111111111111 consumed 12620 of 200000 compute units",
                "Program Vau1t11111111111111111111111111111111111 failed: custom program error: 0x1"
            ]
        },
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 1},
            "accountKeys": ["Auth1111", "Vau1t111", "TokenAcct1111", "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"],
            "instructions": [{"programIdIndex": 3, "accounts": [0, 1, 2], "data": "9xQe"}]
        }}
    }})
}

fn loaded() -> App {
    let mut app = App::new("devnet".into());
    app.tx = Some(solana::parse("4vK9mP", "devnet", &fixture()));
    app.kind = solana::Kind::Tx;
    app.cluster = "devnet".into();
    app.goto(Screen::Execution);
    app.focus_nav = false;
    app
}

fn render(app: &mut App, width: u16, height: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();
    term.draw(|f| screens::draw(f, app)).unwrap();
    let buffer = term.backend().buffer().clone();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn splits_self_cost_from_inclusive_cost() {
    let tx = solana::parse("4vK9mP", "devnet", &fixture());
    assert_eq!(tx.nodes[0].cu, 12620);
    assert_eq!(tx.nodes[0].self_cu, 12620 - 8420);
    assert_eq!(tx.nodes[0].children, 1);
    assert_eq!(tx.nodes[1].self_cu, 8420);
    assert_eq!(tx.failed_node, Some(1));
    assert_eq!(tx.error.as_deref(), Some("custom program error: 0x1"));
    assert_eq!(tx.accounts[0].role(), "signer, writable");
    assert_eq!(tx.accounts[3].role(), "readonly");
    assert_eq!(tx.balances.len(), 1);
}

#[test]
fn execution_screen_shows_tree_error_and_chart() {
    let mut app = loaded();
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("EXECUTION FLOW"));
    assert!(screen.contains("└─"));
    assert!(screen.contains("custom program error: 0x1"));
    assert!(screen.contains("SELF COST"));
    assert!(screen.contains("TOTAL (inclusive)"));
    assert!(screen.contains("signer, writable"));
}

#[test]
fn collapsing_hides_nested_calls() {
    let mut app = loaded();
    assert_eq!(app.visible_nodes().len(), 2);
    assert_eq!(app.selected_node(), Some(1), "selection starts on the failure");

    on_key(&mut app, KeyEvent::from(KeyCode::Left));
    assert_eq!(app.visible_nodes().len(), 1, "left from a leaf collapses its parent");
    assert_eq!(app.selected_node(), Some(0));
    assert!(render(&mut app, 120, 34).contains("(+1)"));

    on_key(&mut app, KeyEvent::from(KeyCode::Right));
    assert_eq!(app.visible_nodes().len(), 2);
}

#[test]
fn navigation_switches_workspaces_and_modes() {
    let mut app = loaded();
    app.goto(Screen::StateDiff);
    assert!(render(&mut app, 120, 34).contains("STATE DIFF"));
    app.goto(Screen::Logs);
    assert!(render(&mut app, 120, 34).contains("PROGRAM LOGS"));
    on_key(&mut app, KeyEvent::from(KeyCode::Char('o')));
    on_key(&mut app, KeyEvent::from(KeyCode::Char('7')));
    assert!(render(&mut app, 120, 34).contains("signature › 7"));
    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(matches!(app.mode, Mode::Normal));
    on_key(&mut app, KeyEvent::from(KeyCode::Char('?')));
    assert!(render(&mut app, 120, 34).contains("expand / collapse"));
    on_key(&mut app, KeyEvent::from(KeyCode::Char('q')));
    assert!(!app.quit);
}

#[test]
fn narrow_terminal_drops_side_panels() {
    let mut app = loaded();
    let screen = render(&mut app, 80, 24);
    assert!(!screen.contains("SELECTED INSTRUCTION"));
    assert!(screen.contains("EXECUTION FLOW"));
}

#[test]
fn detail_panel_shows_selected_instruction() {
    let mut app = loaded();
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("SELECTED INSTRUCTION"));
    assert!(screen.contains("8,420 self"));
    assert!(screen.contains("Failed"));
}

#[test]
fn search_filters_rows_and_fades_the_tree() {
    let mut app = loaded();
    app.goto(Screen::Logs);
    let all = app.rows();
    on_key(&mut app, KeyEvent::from(KeyCode::Char('/')));
    for c in "token".chars() {
        on_key(&mut app, KeyEvent::from(KeyCode::Char(c)));
    }
    assert!(app.rows() < all && app.rows() > 0);
    assert!(render(&mut app, 120, 34).contains("match(es)"));

    on_key(&mut app, KeyEvent::from(KeyCode::Enter));
    app.goto(Screen::Execution);
    app.jump_to_match();
    assert_eq!(app.selected_node(), Some(1));

    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(app.search.is_empty());
    assert_eq!(app.rows(), 2);
}

#[test]
fn open_prompt_rejects_blank_input() {
    let mut app = loaded();
    on_key(&mut app, KeyEvent::from(KeyCode::Char('o')));
    on_key(&mut app, KeyEvent::from(KeyCode::Enter));
    assert!(app.message.is_empty());
    assert!(app.tx.is_some());
    assert!(matches!(app.mode, Mode::Normal));
}

#[test]
fn cluster_dropdown_opens_on_click_and_switches_network() {
    let mut app = loaded();
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("● devnet ▾"));
    assert!(!screen.contains("NETWORK"));

    let button = app
        .hits
        .iter()
        .find(|hit| hit.click == Click::ClusterMenu)
        .map(|hit| (hit.area.x, hit.area.y))
        .expect("cluster button is clickable");
    app.click(button.0, button.1);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("NETWORK"));
    assert!(screen.contains("testnet"));

    let item = app
        .hits
        .iter()
        .find(|hit| hit.click == Click::Cluster("testnet".to_string()))
        .map(|hit| (hit.area.x, hit.area.y))
        .expect("dropdown item is clickable");
    app.click(item.0, item.1);
    assert_eq!(app.cluster, "testnet");
    assert!(!app.cluster_menu);
    assert!(render(&mut app, 120, 34).contains("● testnet ▾"));
}

#[test]
fn instruction_is_a_drill_in_screen_not_a_section() {
    let mut app = loaded();
    app.goto(Screen::Overview);
    let screen = render(&mut app, 120, 34);
    assert!(
        !app.sections()
            .iter()
            .any(|(screen, _, _)| *screen == Screen::Invocation),
        "the drill-in view is not a listed section"
    );
    assert!(screen.contains("┌ Execution"));

    app.goto(Screen::Execution);
    app.inspect_invocation();
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("INSTRUCTION"));

    on_key(&mut app, KeyEvent::from(KeyCode::Char('b')));
    assert!(matches!(app.screen, Screen::Execution));
    on_key(&mut app, KeyEvent::from(KeyCode::Char('b')));
    assert!(matches!(app.screen, Screen::Overview));
}

#[test]
fn value_flow_derives_transfers_and_links_to_instructions() {
    let mut app = App::new("devnet".into());
    app.tx = Some(solana::parse("4vK9mP", "devnet", &transfer_fixture()));
    app.kind = solana::Kind::Tx;
    app.focus_nav = false; // what loading a transaction does
    app.goto(Screen::Flow);

    let transfers = solana::transfers(app.tx().unwrap());
    assert_eq!(transfers.len(), 2);
    assert_eq!(transfers[0].kind, "System::Transfer");
    assert!((transfers[0].amount - 1.5).abs() < 1e-9);
    assert_eq!(transfers[1].kind, "Token::TransferChecked");
    assert!((transfers[1].amount - 2.5).abs() < 1e-9);

    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("VALUE FLOW"));
    assert!(screen.contains("▶"));
    assert!(screen.contains("-1.500000 SOL"));
    assert!(screen.contains("System::Transfer"));
    assert!(screen.contains("+2.500000"));

    on_key(&mut app, KeyEvent::from(KeyCode::Down));
    on_key(&mut app, KeyEvent::from(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Invocation));
    assert_eq!(app.node_index, Some(1));
}

#[test]
fn networks_switch_from_the_keyboard() {
    let mut app = loaded();
    app.tx = None;
    on_key(&mut app, KeyEvent::from(KeyCode::Char(']')));
    assert_eq!(app.cluster, "testnet");
    on_key(&mut app, KeyEvent::from(KeyCode::Char(']')));
    assert_eq!(app.cluster, "localnet");
    on_key(&mut app, KeyEvent::from(KeyCode::Char('[')));
    assert_eq!(app.cluster, "testnet");
    assert!(!app.cluster_menu, "direct switching never opens the dropdown");
}

#[test]
fn cluster_dropdown_is_keyboard_driven() {
    let mut app = loaded();
    on_key(&mut app, KeyEvent::from(KeyCode::Char('c')));
    assert!(app.cluster_menu);
    on_key(&mut app, KeyEvent::from(KeyCode::Down));
    on_key(&mut app, KeyEvent::from(KeyCode::Enter));
    assert_eq!(app.cluster, "testnet");

    on_key(&mut app, KeyEvent::from(KeyCode::Char('c')));
    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(!app.cluster_menu);
    assert_eq!(app.cluster, "testnet");
}

#[test]
fn clicking_a_section_opens_it() {
    let mut app = loaded();
    app.goto(Screen::Overview);
    render(&mut app, 120, 34);
    let logs_row = app
        .sections()
        .iter()
        .position(|(screen, _, _)| *screen == Screen::Logs)
        .expect("logs is a section");
    let hit = app
        .hits
        .iter()
        .filter(|hit| hit.click == Click::Row(logs_row))
        .map(|hit| (hit.area.x, hit.area.y))
        .next_back()
        .expect("section row is clickable");
    app.click(hit.0, hit.1);
    assert!(matches!(app.screen, Screen::Logs));
    assert!(render(&mut app, 120, 34).contains("PROGRAM LOGS"));
}

#[test]
fn overview_is_the_hub_for_every_section() {
    let mut app = loaded();
    app.goto(Screen::Overview);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("┌ Execution"), "sections render as boxes");
    assert!(screen.contains("failed at 1.1"));
    assert!(screen.contains("┌ Value Flow"));
    assert!(screen.contains("lines"));

    app.list.select(Some(0));
    on_key(&mut app, KeyEvent::from(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Execution));
    assert!(!app.focus_nav, "entering a section keeps focus in the panel");
    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(matches!(app.screen, Screen::Overview), "esc returns to the hub");

    app.account = Some(solana::parse_account("8tK4iuyx", &account_fixture()));
    app.kind = solana::Kind::Account;
    app.goto(Screen::Info);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("┌ Data"));
    assert!(screen.contains("82 B"));
    assert!(!screen.contains("Execution"));

    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(app.focus_nav, "focus returns to the history sidebar");
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("HISTORY"));
}

#[test]
fn failed_transactions_open_on_the_failing_instruction() {
    let mut app = App::new("devnet".into());
    app.tx = Some(solana::parse("4vK9mP", "devnet", &fixture()));
    app.kind = solana::Kind::Tx;
    app.goto(Screen::Execution);

    assert_eq!(app.selected_node(), app.tx().unwrap().failed_node);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("custom program error: 0x1"));
    assert!(screen.contains("8,420 self"));
}

#[test]
fn program_addresses_derive_off_curve() {
    let token = solana::bs58_decode("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA");
    let mint = solana::bs58_decode("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
    let owner = solana::bs58_decode("BdHB1RVLPXjs1yvH1Nt1rMW4nNzBjSuRtsvBh5zm8BBA");
    let ata = solana::bs58_decode("ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL");

    let (derived, bump) = idl::find_program_address(&[&owner, &token, &mint], &ata).unwrap();
    assert!(bump > 240, "canonical bumps are near 255, got {bump}");
    assert_eq!(derived.len(), 32);

    let (again, same_bump) = idl::find_program_address(&[&owner, &token, &mint], &ata).unwrap();
    assert_eq!((derived, bump), (again, same_bump), "derivation is deterministic");
}

#[test]
fn idl_decodes_errors_instructions_and_accounts() {
    let idl = json!({
        "address": "Vau1t1111111111111111111111111111111111111",
        "instructions": [{
            "name": "withdraw",
            "discriminator": [1, 2, 3, 4, 5, 6, 7, 8],
            "accounts": [{"name": "vault"}, {"name": "authority"}],
            "args": [{"name": "amount", "type": "u64"}, {"name": "memo", "type": "string"}]
        }],
        "accounts": [{"name": "Vault", "discriminator": [9, 9, 9, 9, 9, 9, 9, 9]}],
        "types": [{"name": "Vault", "type": {"fields": [
            {"name": "owner", "type": "pubkey"},
            {"name": "balance", "type": "u64"},
            {"name": "frozen", "type": "bool"}
        ]}}],
        "errors": [{"code": 6001, "name": "SlippageExceeded", "msg": "price moved beyond tolerance"}]
    });

    let program = idl::parse(&idl);
    assert_eq!(program.flavor, idl::Flavor::Anchor);
    let (name, message) = idl::error(&program, 6001).unwrap();
    assert_eq!(name, "SlippageExceeded");
    assert_eq!(message, "price moved beyond tolerance");
    assert!(idl::error(&program, 6002).is_none());

    let mut data = vec![1, 2, 3, 4, 5, 6, 7, 8];
    data.extend_from_slice(&7_500_000u64.to_le_bytes());
    data.extend_from_slice(&2u32.to_le_bytes());
    data.extend_from_slice(b"hi");
    let decoded = idl::instruction(&program, &data).unwrap();
    assert_eq!(decoded.name, "withdraw");
    assert_eq!(decoded.args[0], ("amount".into(), "7500000".into()));
    assert_eq!(decoded.args[1], ("memo".into(), "hi".into()));
    assert_eq!(
        decoded.specs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["vault", "authority"]
    );

    let mut account_data = vec![9u8; 8];
    account_data.extend_from_slice(&solana::bs58_decode("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"));
    account_data.extend_from_slice(&42u64.to_le_bytes());
    account_data.push(1);
    let (layout, fields) = idl::account(&program, &account_data).unwrap();
    assert_eq!(layout, "Vault");
    assert_eq!(fields[0].1, "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v");
    assert_eq!(fields[1], ("balance".into(), "42".into()));
    assert_eq!(fields[2], ("frozen".into(), "true".into()));
}

#[test]
fn cached_idls_stay_out_of_the_history_list() {
    let mut app = loaded();
    app.entries = solana::entries("devnet");
    assert!(
        !app.entries.iter().any(|entry| entry.key.starts_with("idl-")),
        "IDL cache files are not browsable entities"
    );
}

/// The note bodies of a diagnosis, in rendered order.
fn note_texts(failure: &diagnose::Failure) -> Vec<String> {
    failure.notes.iter().map(|note| note.text.clone()).collect()
}

#[test]
fn unknown_codes_are_inferred_from_the_idl_flavor() {
    use idl::Flavor;

    let (headline, meaning, hint) = diagnose::infer_custom(6001, Some(Flavor::Anchor));
    assert!(headline.contains("Anchor user error #1"));
    assert!(meaning.contains("does not list"));
    assert!(hint.contains("older than the deployed program"));

    let (headline, _, hint) = diagnose::infer_custom(2006, Some(Flavor::Anchor));
    assert_eq!(headline, "ConstraintSeeds");
    assert!(hint.contains("framework"));

    let (headline, meaning, hint) = diagnose::infer_custom(3, Some(Flavor::Shank));
    assert!(headline.contains("program error #3"), "{headline}");
    assert!(meaning.contains("number their errors from 0"));
    assert!(hint.contains("4th entry"), "{hint}");

    let (headline, _, hint) = diagnose::infer_custom(7, Some(Flavor::Codama));
    assert!(headline.contains("program error #7"));
    assert!(hint.contains("8th entry"));

    // Custom codes are u32, and the last one has no u32 successor.
    let (_, _, hint) = diagnose::infer_custom(u32::MAX, Some(Flavor::Shank));
    assert!(hint.contains("4294967296th entry"), "{hint}");

    let (headline, _, hint) = diagnose::infer_custom(3, None);
    assert!(headline.contains("custom program error 3"));
    assert_eq!(hint, diagnose::NO_IDL_HINT);
}

#[test]
fn custom_error_names_come_from_the_workspace_table() {
    let parsed = workspace::parse(
        r#"
        [errors.Vau1t11111111111111111111111111111111111]
        3 = "InsufficientLiquidity: the pool cannot cover this swap"
        9 = "PoolPaused"
        12 = ""
        "#,
    );
    let table = &parsed["errors.Vau1t11111111111111111111111111111111111"];
    assert_eq!(table["3"], "InsufficientLiquidity: the pool cannot cover this swap");
    assert_eq!(table["9"], "PoolPaused");
    assert_eq!(table["12"], "", "an empty stub is a placeholder, not a name");
}

#[test]
fn shank_idls_are_detected_and_decoded() {
    let shank = json!({
        "version": "1.0.0",
        "name": "mpl_token_metadata",
        "instructions": [{
            "name": "CreateMetadataAccount",
            "accounts": [
                {"name": "metadata", "isMut": true, "isSigner": false},
                {"name": "payer", "isMut": true, "isSigner": true}
            ],
            "args": [{"name": "lamports", "type": "u64"}],
            "discriminant": {"type": "u8", "value": 33}
        }],
        "accounts": [{"name": "Metadata", "type": {"kind": "struct", "fields": [
            {"name": "updateAuthority", "type": "publicKey"},
            {"name": "primarySaleHappened", "type": "bool"}
        ]}}],
        "errors": [{"code": 0, "name": "InstructionUnpackError", "msg": "Instruction unpack error"}],
        "metadata": {"origin": "shank", "address": "metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s"}
    });

    let program = idl::parse(&shank);
    assert_eq!(program.flavor, idl::Flavor::Shank);
    assert_eq!(
        program.address.as_deref(),
        Some("metaqbxxUerdq28cj1RbAWkYQm3ybzjb6a8bt518x1s")
    );
    assert_eq!(
        program.instructions[0].discriminator,
        vec![33],
        "shank uses a single-byte discriminant"
    );
    assert!(program.instructions[0].accounts[1].signer);
    assert!(program.instructions[0].accounts[0].writable);

    let mut data = vec![33u8];
    data.extend_from_slice(&4_200_000u64.to_le_bytes());
    let decoded = idl::instruction(&program, &data).unwrap();
    assert_eq!(decoded.name, "CreateMetadataAccount");
    assert_eq!(decoded.args[0], ("lamports".into(), "4200000".into()));

    let (name, message) = idl::error(&program, 0).unwrap();
    assert_eq!(name, "InstructionUnpackError");
    assert_eq!(message, "Instruction unpack error");
}

#[test]
fn codama_idls_are_detected_and_decoded() {
    let codama = json!({
        "kind": "rootNode",
        "standard": "codama",
        "program": {
            "kind": "programNode",
            "name": "vault",
            "publicKey": "Vau1t11111111111111111111111111111111111",
            "accounts": [{
                "kind": "accountNode",
                "name": "vault",
                "data": {"kind": "structTypeNode", "fields": [
                    {"kind": "structFieldTypeNode", "name": "discriminator", "type": {"kind": "numberTypeNode", "format": "u8"},
                     "defaultValue": {"kind": "numberValueNode", "number": 7}, "defaultValueStrategy": "omitted"},
                    {"kind": "structFieldTypeNode", "name": "owner", "type": {"kind": "publicKeyTypeNode"}},
                    {"kind": "structFieldTypeNode", "name": "balance", "type": {"kind": "numberTypeNode", "format": "u64"}}
                ]},
                "discriminators": [{"kind": "fieldDiscriminatorNode", "name": "discriminator", "offset": 0}]
            }],
            "instructions": [{
                "kind": "instructionNode",
                "name": "withdraw",
                "accounts": [
                    {"kind": "instructionAccountNode", "name": "vault", "isWritable": true, "isSigner": false},
                    {"kind": "instructionAccountNode", "name": "authority", "isWritable": false, "isSigner": true}
                ],
                "arguments": [
                    {"kind": "instructionArgumentNode", "name": "discriminator", "type": {"kind": "numberTypeNode", "format": "u8"},
                     "defaultValue": {"kind": "numberValueNode", "number": 3}, "defaultValueStrategy": "omitted"},
                    {"kind": "instructionArgumentNode", "name": "amount", "type": {"kind": "numberTypeNode", "format": "u64"}},
                    {"kind": "instructionArgumentNode", "name": "memo", "type": {"kind": "sizePrefixTypeNode", "type": {"kind": "stringTypeNode"}}}
                ],
                "discriminators": [{"kind": "fieldDiscriminatorNode", "name": "discriminator", "offset": 0}]
            }],
            "errors": [{"kind": "errorNode", "name": "vaultLocked", "code": 6001, "message": "the vault is locked"}]
        }
    });

    let program = idl::parse(&codama);
    assert_eq!(program.flavor, idl::Flavor::Codama);
    assert_eq!(
        program.address.as_deref(),
        Some("Vau1t11111111111111111111111111111111111")
    );
    assert_eq!(program.instructions[0].discriminator, vec![3]);
    assert!(program.instructions[0].accounts[1].signer);
    assert!(!program.instructions[0].accounts[1].writable);

    let mut data = vec![3u8];
    data.extend_from_slice(&999u64.to_le_bytes());
    data.extend_from_slice(&2u32.to_le_bytes());
    data.extend_from_slice(b"ok");
    let decoded = idl::instruction(&program, &data).unwrap();
    assert_eq!(decoded.name, "withdraw");
    assert_eq!(decoded.args[0], ("amount".into(), "999".into()));
    assert_eq!(decoded.args[1], ("memo".into(), "ok".into()));
    assert_eq!(
        decoded.specs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["vault", "authority"]
    );

    let mut account_data = vec![7u8];
    account_data.extend_from_slice(&solana::bs58_decode("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"));
    account_data.extend_from_slice(&55u64.to_le_bytes());
    let (layout, fields) = idl::account(&program, &account_data).unwrap();
    assert_eq!(layout, "vault");
    assert_eq!(fields[1], ("balance".into(), "55".into()));

    let (name, message) = idl::error(&program, 6001).unwrap();
    assert_eq!(name, "vaultLocked");
    assert_eq!(message, "the vault is locked");
}

#[test]
fn idl_errors_replace_the_generic_anchor_headline() {
    let mut tx = solana::parse("s", "devnet", &fixture());
    let idl = json!({"errors": [{"code": 6001, "name": "VaultLocked", "msg": "the vault is locked"}]});
    let failure = tx.failure.as_mut().unwrap();
    failure.code = diagnose::Code::Custom(6001);
    failure.headline = "Anchor user error #1".into();

    let (name, message) = idl::error(&idl::parse(&idl), 6001).unwrap();
    assert_eq!(name, "VaultLocked");
    assert_eq!(message, "the vault is locked");
}

#[test]
fn instruction_errors_decode_into_a_diagnosis() {
    use diagnose::Code;

    let anchor = json!({"InstructionError": [5, {"Custom": 6001}]});
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let failure = diagnose::failure(&anchor, &nodes, &[], 1000, 200_000).unwrap();
    assert_eq!(failure.code, Code::Custom(6001));
    assert_eq!(failure.instruction, Some(5));
    assert_eq!(failure.headline, "Anchor user error #1");
    assert!(
        failure.label().ends_with(": Anchor user error #1"),
        "{}",
        failure.label()
    );
    assert!(note_texts(&failure).iter().any(|t| t.contains("error enum")));

    let seeds = json!({"InstructionError": [0, {"Custom": 2006}]});
    let failure = diagnose::failure(&seeds, &nodes, &[], 1000, 200_000).unwrap();
    assert!(failure.headline.contains("ConstraintSeeds"));
    assert_eq!(failure.label(), "error[anchor.2006]: ConstraintSeeds");
    assert!(failure.meaning.contains("seeds constraint"));
    assert!(note_texts(&failure).iter().any(|t| t.contains("re-derive the PDA")));

    let signature = json!({"InstructionError": [0, "MissingRequiredSignature"]});
    let failure = diagnose::failure(&signature, &nodes, &[], 1000, 200_000).unwrap();
    assert_eq!(failure.code, Code::Named("MissingRequiredSignature".into()));
    assert!(failure.meaning.contains("must sign"));
    assert!(note_texts(&failure).iter().any(|t| t.contains("no signature from")));

    assert!(diagnose::failure(&Value::Null, &nodes, &[], 0, 0).is_none());
}

#[test]
fn validation_flags_signer_writable_address_and_pda_mismatches() {
    use validate::Level;

    let tx = solana::parse("4vK9mP", "devnet", &constraint_fixture());
    let node = &tx.nodes[0];
    let specs = json!([
        {"name": "authority", "signer": true, "writable": true},
        {"name": "vault", "writable": true, "pda": {"seeds": [
            {"kind": "const", "value": [118, 97, 117, 108, 116]},
            {"kind": "account", "path": "authority"}
        ]}}
    ]);
    let specs = idl::account_specs(&specs);

    let findings = validate::declared_findings(&specs, node);
    let pda = findings
        .iter()
        .find(|f| f.message.contains("PDA"))
        .expect("the vault PDA mismatch is caught");
    assert_eq!(pda.index, 1);
    assert_eq!(pda.role, "vault");
    assert_eq!(pda.level, Level::Error);
    assert_eq!(pda.actual.as_deref(), Some("Vau1t111"));
    assert!(pda.expected.as_deref().is_some_and(|key| key.len() > 32));

    // More accounts than declared is `remaining_accounts`: the declared prefix
    // still checks, and nothing is said about the rest.
    let partial = json!([{"name": "authority", "signer": true, "writable": true}]);
    assert!(
        validate::declared_findings(&idl::account_specs(&partial), node).is_empty(),
        "the declared prefix is right, so there is nothing to say"
    );

    let fixed = json!([{"name": "authority"}, {"name": "token_program", "address": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"}]);
    let findings = validate::declared_findings(&idl::account_specs(&fixed), node);
    let address = findings.iter().find(|f| f.message.contains("address")).unwrap();
    assert_eq!(
        address.expected.as_deref(),
        Some("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA")
    );
    assert_eq!(address.actual.as_deref(), Some("Vau1t111"));
}

#[test]
fn validation_flags_token_and_rent_problems_from_account_state() {
    use std::collections::HashMap;

    let tx = solana::parse("4vK9mP", "devnet", &constraint_fixture());
    let node = &tx.nodes[0];
    let mut data = vec![0u8; 165];
    data[0..32].copy_from_slice(&solana::bs58_decode("EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"));
    data[32..64].copy_from_slice(&solana::bs58_decode("BdHB1RVLPXjs1yvH1Nt1rMW4nNzBjSuRtsvBh5zm8BBA"));

    let mut state = HashMap::new();
    state.insert(
        "Vau1t111".to_string(),
        solana::AccountState {
            owner: solana::TOKEN.to_string(),
            lamports: 100,
            data,
        },
    );

    let roles = vec!["mint".to_string(), "associated_token".to_string()];
    let findings = validate::state_findings(node, &roles, &state, |_| Some(2_039_280), &Default::default(), None);
    let ata = findings
        .iter()
        .find(|f| f.message.contains("associated token account"))
        .expect("a role named associated_* must be the canonical ATA");
    assert_eq!(ata.level, validate::Level::Error);
    assert!(ata.expected.as_deref().is_some_and(|key| key.len() > 32));

    let quiet = validate::state_findings(node, &[], &state, |_| Some(2_039_280), &Default::default(), None);
    assert!(
        quiet.iter().all(|f| f.message.contains("rent-exempt")),
        "an undeclared token account is not second-guessed"
    );
    let rent = findings.iter().find(|f| f.message.contains("rent-exempt")).unwrap();
    assert_eq!(rent.level, validate::Level::Warn);
    assert_eq!(rent.expected.as_deref(), Some("0.002039280 SOL"));
    assert_eq!(rent.actual.as_deref(), Some("0.000000100 SOL"));

    let empty: HashMap<String, solana::AccountState> = HashMap::new();
    assert!(validate::state_findings(node, &[], &empty, |_| None, &Default::default(), None).is_empty());
}

#[test]
fn anchor_logs_yield_account_source_and_expected_values() {
    let logs: Vec<String> = [
        "Program Vau1t11111111111111111111111111111111111 invoke [1]",
        "Program log: Instruction: Withdraw",
        "Program log: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.",
        "Program log: Left:",
        "Program log: 3sPq1aBxGv2kkR7ZLczdKJ2w7xkGk4trQJcM3pQWvNnT",
        "Program log: Right:",
        "Program log: 7xKX9mPaRvQw1bNcTzWd4rYfG6hJ8uL2sE5vA3dC9kFq",
        "Program Vau1t11111111111111111111111111111111111 failed: custom program error: 0x7d6",
    ]
    .map(String::from)
    .to_vec();

    let parsed = anchor::log(&logs);
    assert_eq!(parsed.account.as_deref(), Some("vault"));
    assert_eq!(parsed.name.as_deref(), Some("ConstraintSeeds"));
    assert_eq!(parsed.number, Some(2006));
    assert_eq!(parsed.message.as_deref(), Some("A seeds constraint was violated"));
    let pair = |left: &str, right: &str| Some((left.to_string(), right.to_string()));
    assert_eq!(
        parsed.compared,
        pair(
            "3sPq1aBxGv2kkR7ZLczdKJ2w7xkGk4trQJcM3pQWvNnT",
            "7xKX9mPaRvQw1bNcTzWd4rYfG6hJ8uL2sE5vA3dC9kFq"
        )
    );

    // `require_eq!` on plain values logs them inline instead.
    let inline: Vec<String> = ["Program log: Left: 5", "Program log: Right: 7"]
        .map(String::from)
        .to_vec();
    let parsed = anchor::log(&inline);
    assert_eq!(parsed.compared, pair("5", "7"));

    let thrown = ["Program log: AnchorError thrown in programs/vault/src/lib.rs:88. Error Code: Unauthorized. Error Number: 6000. Error Message: not the owner."]
        .map(String::from)
        .to_vec();
    let parsed = anchor::log(&thrown);
    assert_eq!(parsed.source.as_deref(), Some("programs/vault/src/lib.rs:88"));
    assert_eq!(parsed.name.as_deref(), Some("Unauthorized"));
    assert_eq!(parsed.number, Some(6000));
}

#[test]
fn a_constraint_failure_renders_expected_against_actual() {
    let mut app = App::new("devnet".into());
    app.tx = Some(solana::parse("4vK9mP", "devnet", &constraint_fixture()));
    app.kind = solana::Kind::Tx;
    app.goto(Screen::Overview);

    let failure = app.tx().unwrap().failure.as_ref().unwrap();
    assert!(failure.headline.contains("ConstraintSeeds"));
    assert_eq!(failure.account.as_deref(), Some("vault"));
    assert_eq!(failure.source.as_deref(), Some("programs/vault/src/lib.rs:88"));

    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("account"));
    assert!(screen.contains("vault"));
    assert!(screen.contains("expected"));
    assert!(screen.contains("7xKX9mPaRvQw1bNcTzWd4rYfG6hJ8uL2sE5vA3dC9kFq"));
    assert!(screen.contains("actual"));
    assert!(screen.contains("3sPq1aBxGv2kkR7ZLczdKJ2w7xkGk4trQJcM3pQWvNnT"));
    assert!(screen.contains("programs/vault/src/lib.rs:88"));
    assert!(screen.contains("failed the constraint"));
}

#[test]
fn logs_nest_under_the_invocation_that_emitted_them() {
    let tx = solana::parse("4vK9mP", "devnet", &fixture());
    let frames = tx.log_frames();
    let depth_of = |needle: &str| {
        let index = tx.logs.iter().position(|line| line.contains(needle)).unwrap();
        frames[index].map(|node| tx.nodes[node].depth)
    };

    assert_eq!(depth_of("Instruction: Withdraw"), Some(0));
    assert_eq!(depth_of("Instruction: TransferChecked"), Some(1));
    assert_eq!(
        depth_of("consumed 8420"),
        Some(1),
        "inner frame owns its own meter line"
    );

    let mut app = loaded();
    app.goto(Screen::Logs);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("1.1"), "log rows carry the frame path");
}

#[test]
fn workspace_config_parses_sections_and_labels() {
    let parsed = workspace::parse(
        r#"
        # a comment
        idl_dir = "idls"

        [idl]
        Vau1t11111111111111111111111111111111111 = "idls/vault.json"

        [programs]
        Vau1t11111111111111111111111111111111111 = "Vault"   # trailing comment

        [accounts]
        Auth1111 = "treasury"
        "#,
    );

    assert_eq!(parsed[""]["idl_dir"], "idls");
    assert_eq!(
        parsed["idl"]["Vau1t11111111111111111111111111111111111"],
        "idls/vault.json"
    );
    assert_eq!(parsed["programs"]["Vau1t11111111111111111111111111111111111"], "Vault");
    assert_eq!(parsed["accounts"]["Auth1111"], "treasury");
    assert!(workspace::parse("").is_empty());
}

#[test]
fn heuristics_suggest_a_fix_per_failure_class() {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let fix = |err: Value, logs: Vec<String>, cu, limit| {
        diagnose::failure(&err, &nodes, &logs, cu, limit)
            .map(|f| note_texts(&f).join(" | "))
            .unwrap_or_default()
    };

    let blockhash = fix(json!("BlockhashNotFound"), vec![], 0, 0);
    assert!(blockhash.contains("fetch a fresh one and re-sign"));

    let compute = fix(
        json!({"InstructionError": [0, "ProgramFailedToComplete"]}),
        vec![
            "Program Vau1t11111111111111111111111111111111111 consumed 200000 of 200000 compute units".into(),
            "Program failed to complete: exceeded CUs meter at BPF instruction".into(),
        ],
        200_000,
        200_000,
    );
    assert!(compute.contains("ran out of compute: 200000 of 200000"));
    assert!(compute.contains("SetComputeUnitLimit"));

    let rent = fix(
        json!({"InstructionError": [0, {"Custom": 0}]}),
        vec!["Program log: Transfer: insufficient lamports 890880, need 2039280".into()],
        0,
        0,
    );
    assert!(
        rent.contains("0.001148400 more SOL"),
        "shows the exact shortfall: {rent}"
    );
    assert!(
        rent.contains("holds 0.000890880 SOL but the transfer needs 0.002039280"),
        "names both sides of the transfer: {rent}"
    );
    // The error here is the token program's NotRentExempt, so rent advice from
    // its table is right; the transfer note alone must not claim rent.
    let shortfall = rent.split(" | ").find(|note| note.contains("transfer needs")).unwrap();
    assert!(
        !shortfall.contains("rent"),
        "a transfer shortfall is not a rent figure: {shortfall}"
    );

    let in_use = fix(
        json!({"InstructionError": [0, {"Custom": 0}]}),
        vec!["Program log: Allocate: account Vau1t111 already in use".into()],
        0,
        0,
    );
    assert!(in_use.contains("init_if_needed"));

    let discriminator = fix(json!({"InstructionError": [0, {"Custom": 101}]}), vec![], 0, 0);
    assert!(discriminator.contains("does not recognise this instruction"));

    let panic = fix(
        json!({"InstructionError": [0, "ProgramFailedToComplete"]}),
        vec!["Program log: panicked at 'attempt to subtract with overflow'".into()],
        0,
        0,
    );
    assert!(panic.contains("checked_* or saturating_*"), "{panic}");

    // Runtime names the old hand-written table missed entirely.
    let seeds = fix(json!({"InstructionError": [0, "InvalidSeeds"]}), vec![], 0, 0);
    assert!(seeds.contains("re-derive the PDA"), "{seeds}");

    let keys = fix(json!({"InstructionError": [0, "NotEnoughAccountKeys"]}), vec![], 0, 0);
    assert!(keys.contains("fewer accounts were passed"), "{keys}");

    // The runtime calls it `Computational`, so the old table never matched it.
    let budget = diagnose::failure(
        &json!({"InstructionError": [0, "ComputationalBudgetExceeded"]}),
        &nodes,
        &[],
        200_000,
        200_000,
    )
    .unwrap();
    assert!(
        budget.meaning.contains("ran out of compute units"),
        "{}",
        budget.meaning
    );
}

#[test]
fn token_program_errors_use_the_token_table() {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let failure = diagnose::failure(&json!({"InstructionError": [0, {"Custom": 1}]}), &nodes, &[], 0, 0).unwrap();
    assert_eq!(failure.headline, "InsufficientFunds");
    assert_eq!(failure.label(), "error[token.1]: InsufficientFunds");
    assert!(failure.meaning.contains("not hold enough tokens"));
}

#[test]
fn instruction_names_come_from_program_logs() {
    let tx = solana::parse("s", "devnet", &fixture());
    assert_eq!(tx.nodes[0].name.as_deref(), Some("Withdraw"));
    assert_eq!(tx.nodes[1].name.as_deref(), Some("TransferChecked"));
    let screen = render(&mut loaded(), 120, 34);
    assert!(screen.contains("Vau1…1111 · Withdraw"));
}

#[test]
fn the_failure_path_is_marked_from_root_to_error() {
    let mut app = loaded();
    let tx = app.tx().unwrap();
    assert_eq!(tx.failure_path(), vec![0, 1]);

    app.goto(Screen::Execution);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("↯"), "ancestors carry the propagation marker");
    assert!(screen.contains("propagated"));
    assert!(screen.contains("✕"));

    app.collapsed.insert(0);
    app.focus_failure();
    assert!(!app.collapsed.contains(&0), "ancestors expand to reveal the failure");
}

#[test]
fn topbar_shows_only_the_loaded_entity() {
    let mut app = loaded();
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("Slot 312,441,221"));
    assert!(screen.contains("CU 12,620"));

    app.account = Some(solana::parse_account("8tK4iuyx", &account_fixture()));
    app.kind = solana::Kind::Account;
    app.goto(Screen::Info);
    let screen = render(&mut app, 120, 34);
    assert!(!screen.contains("Slot 312,441,221"));
    assert!(!screen.contains("CU 12,620"));
    assert!(screen.contains("Balance 0.002039280 SOL"));
    assert!(screen.contains("Size 82 B"));
}

#[test]
fn escape_pages_back_through_visited_entities() {
    let mut app = loaded();
    app.goto(Screen::Accounts);
    app.account = Some(solana::parse_account("8tK4iuyx", &account_fixture()));
    app.kind = solana::Kind::Account;
    app.stack.push(app::Location {
        kind: solana::Kind::Tx,
        key: "4vK9mP".into(),
        screen: Screen::Accounts,
    });
    app.goto(Screen::Info);
    app.focus_nav = true;

    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert_eq!(app.kind, solana::Kind::Tx);
    assert!(matches!(app.screen, Screen::Accounts));

    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(app.focus_nav);
}

#[test]
fn opening_an_entity_directly_clears_the_back_stack() {
    let mut app = loaded();
    app.stack.push(app::Location {
        kind: solana::Kind::Tx,
        key: "4vK9mP".into(),
        screen: Screen::Accounts,
    });

    app.open_account("8tK4iuyx");
    assert!(app.stack.is_empty(), "history/prompt navigation starts a fresh stack");

    app.account = Some(solana::parse_account("8tK4iuyx", &account_fixture()));
    app.kind = solana::Kind::Account;
    app.focus_nav = true;
    on_key(&mut app, KeyEvent::from(KeyCode::Esc));
    assert!(app.focus_nav);
}

#[test]
fn enter_on_an_account_row_fetches_that_account() {
    let mut app = loaded();
    app.goto(Screen::Accounts);
    app.list.select(Some(1));
    let key = app.selected_account().expect("account row resolves to a pubkey");
    assert_eq!(key, "Vau1t111");

    app.goto(Screen::Execution);
    app.list.select(Some(1));
    assert_eq!(app.selected_account(), None, "the tree never opens accounts");

    on_key(&mut app, KeyEvent::from(KeyCode::Enter));
    assert!(matches!(app.screen, Screen::Invocation));
    assert_eq!(app.node_index, Some(1));
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("INSTRUCTION 1.1"));
    assert!(screen.contains("✕ failed"));
    assert!(screen.contains("Call path"));
    assert!(screen.contains("Vau1…1111 · Withdraw  →  Token Program · TransferChecked"));
    assert!(screen.contains("custom program error: 0x1"));
    assert!(screen.contains("LOGS"));

    app.list.select(Some(0));
    assert_eq!(app.selected_account().as_deref(), Some("Auth1111"));

    on_key(&mut app, KeyEvent::from(KeyCode::Char('b')));
    assert!(matches!(app.screen, Screen::Execution), "b steps back to the tree");
}

#[test]
fn overview_previews_the_failure_path_and_state_changes() {
    let mut app = loaded();
    app.goto(Screen::Overview);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("BALANCE CHANGES"));
    assert!(screen.contains("PRE"));
    assert!(screen.contains("POST"));
    assert!(screen.contains("CHANGE"));
    assert!(screen.contains("DIAGNOSIS"));
    assert!(screen.contains("instruction 1.1"));
    assert!(screen.contains("Vau1…1111 · Withdraw  →  Token Program · TransferChecked"));
    assert!(screen.contains("Transaction Failed"));
}

#[test]
fn sidebar_lists_entities_by_kind() {
    let mut app = loaded();
    app.entries = vec![
        solana::Entry {
            kind: solana::Kind::Tx,
            key: "4GbWN1uNx2TH78dCtrZszmja1Jg6DW9F426S7QPt5uRa".into(),
            status: Some(Status::Failed),
            detail: " 6 ix  114,678 CU".into(),
            run: None,
        },
        solana::Entry {
            kind: solana::Kind::Account,
            key: "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v".into(),
            status: None,
            detail: "   82 B  Token Program".into(),
            run: None,
        },
    ];
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("tx:4GbW…5uRa"));
    assert!(screen.contains("acc:EPjF…Dt1v"));

    let entry = app
        .hits
        .iter()
        .find(|hit| hit.click == Click::Entry(1))
        .map(|hit| (hit.area.x, hit.area.y))
        .expect("entry row is clickable");
    assert!(entry.1 > 0);
}

#[test]
fn explorer_urls_follow_the_cluster() {
    let mut app = loaded();
    let (kind, key) = app.explorer_target().unwrap();
    assert_eq!(kind, "tx");
    assert_eq!(
        solana::explorer_url(&app.cluster, &kind, &key),
        "https://explorer.solana.com/tx/4vK9mP?cluster=devnet"
    );
    app.tx = None;
    app.set_cluster("mainnet");
    assert_eq!(
        solana::explorer_url("mainnet", "tx", &key),
        "https://explorer.solana.com/tx/4vK9mP"
    );
    assert!(solana::explorer_url("localnet", "address", "abc").contains("customUrl=http%3A"));
}

#[test]
fn account_screens_show_parsed_fields_and_raw_bytes() {
    let mut app = App::new("devnet".into());
    app.account = Some(solana::parse_account("8tK4iuyxABCD", &account_fixture()));
    app.kind = solana::Kind::Account;
    app.goto(Screen::Info);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("0.002039280 SOL"));
    assert!(screen.contains("Token Program"));
    assert!(screen.contains("82 bytes"));
    assert!(screen.contains("SPL Mint"));
    assert!(screen.contains("decimals"));

    app.goto(Screen::Data);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("PARSED — SPL Mint"));
    assert!(screen.contains("RAW (hex)"));
    assert!(screen.contains("00000000"));
}

#[test]
fn instruction_data_is_shown_parsed_and_raw() {
    let transfer = solana::bs58_encode(&[3, 64, 66, 15, 0, 0, 0, 0, 0]);
    let decoded = solana::decode_instruction("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", &transfer);
    let (name, fields) = decoded.expect("token transfer decodes");
    assert_eq!(name, "Transfer");
    assert_eq!(fields[1], ("amount".to_string(), "1000000".to_string()));
    assert_eq!(solana::bs58_decode(&transfer), vec![3, 64, 66, 15, 0, 0, 0, 0, 0]);

    // SetComputeUnitPrice is a u64 of micro-lamports; the limit is a u32.
    let budget = "ComputeBudget111111111111111111111111111111";
    let mut price = vec![3];
    price.extend(5_000_000_000u64.to_le_bytes());
    let (name, fields) = solana::decode_instruction(budget, &solana::bs58_encode(&price)).unwrap();
    assert_eq!(name, "SetComputeUnitPrice");
    assert_eq!(fields[0].1, "5000000000", "above u32::MAX");

    let mut limit = vec![2];
    limit.extend(1_400_000u32.to_le_bytes());
    let (name, fields) = solana::decode_instruction(budget, &solana::bs58_encode(&limit)).unwrap();
    assert_eq!(name, "SetComputeUnitLimit");
    assert_eq!(fields[0].1, "1400000");
}

#[test]
fn clicking_an_account_row_targets_inspection() {
    let mut app = loaded();
    app.goto(Screen::Accounts);
    render(&mut app, 120, 34);
    let inspect = app.hits.iter().filter_map(|hit| match &hit.click {
        Click::Inspect(key) => Some(key.clone()),
        _ => None,
    });
    assert!(inspect.count() >= 3);
}

#[test]
fn a_serialized_transaction_decodes_into_accounts_and_instructions() {
    // the transaction from a recorded sendTransaction, legacy format
    let request: Value = serde_json::from_str(crate::suite::tap::SEND_REQUEST).expect("json");
    let bytes = solana::base64_decode(request["params"][0].as_str().expect("base64"));
    let message = solana::decode_message(&bytes).expect("decoded");
    assert!(message.accounts_complete);
    assert_eq!(
        message.json["accountKeys"][0],
        "4AvpokDPwAV5MBwY4VahxddcDF9AHJHCDbpbUdfUpjWa"
    );
    assert_eq!(
        message.json["accountKeys"][2],
        "2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5"
    );
    assert_eq!(message.json["header"]["numRequiredSignatures"], 1);
    assert_eq!(message.json["instructions"][0]["accounts"], json!([1, 0]));

    // and it feeds the normal parse, so the payer reads as the payer
    let tx = solana::parse(
        "t",
        "tests",
        &json!({"result": {"transaction": {"message": message.json}, "meta": {"err": Value::Null}}}),
    );
    assert_eq!(tx.accounts.len(), 3);
    assert_eq!(tx.accounts[0].role(), "signer, writable");

    // A v0 message naming a lookup table it does not carry: the static keys
    // are real, but an instruction index may point past them, so the account
    // mapping is marked short rather than quietly presented as whole.
    let mut v0: Vec<u8> = vec![1];
    v0.extend(std::iter::repeat_n(0u8, 64));
    v0.push(0x80);
    v0.extend([1, 0, 1]);
    v0.push(2);
    v0.extend(std::iter::repeat_n(7u8, 32));
    v0.extend(std::iter::repeat_n(8u8, 32));
    v0.extend(std::iter::repeat_n(9u8, 32));
    v0.extend([1, 1, 1, 0, 0]); // one instruction: program 1, one account, no data
    v0.push(1); // one lookup table
    v0.extend(std::iter::repeat_n(5u8, 32));
    v0.extend([1, 0]); // one writable index
    v0.push(0); // no readonly indexes
    let message = solana::decode_message(&v0).expect("decoded");
    assert!(!message.accounts_complete, "a loaded address we cannot see");
    assert_eq!(message.json["accountKeys"].as_array().map(Vec::len), Some(2));

    // The same message claiming two readonly indexes it does not carry.
    let mut truncated = v0.clone();
    *truncated.last_mut().unwrap() = 2;
    assert!(
        solana::decode_message(&truncated).is_none(),
        "the last table runs past the end"
    );

    assert!(solana::decode_message(b"nowhere near a transaction").is_none());
}

#[test]
fn the_overview_names_the_payer_and_what_it_held() {
    // a real transaction: preBalances[0] is what the chain recorded
    let mut app = loaded();
    app.goto(Screen::Overview);
    let screen = render(&mut app, 120, 34);
    assert!(screen.contains("payer"), "{screen}");
    assert!(screen.contains("held 1.0000 SOL"), "{screen}");

    // one that never landed: a live snapshot, said to be one
    let mut app = App::new("tests".into());
    app.tx = Some(solana::parse(
        "t",
        "tests",
        &json!({
            "result": {
                "meta": {
                    "err": {"InstructionError": [0, {"Custom": 6000}]},
                    "logMessages": [
                        "Program Vau1t11111111111111111111111111111111111 invoke [1]",
                        "Program log: Instruction: Deposit",
                        "Program Vau1t11111111111111111111111111111111111 failed: custom program error: 0x1770",
                    ],
                },
                "transaction": {"message": {
                    "accountKeys": ["4AvpokDPwAV5MBwY4VahxddcDF9AHJHCDbpbUdfUpjWa"],
                    "instructions": [],
                    "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 0},
                }},
            },
            "patp": {"payerBalance": 2_500_000_000u64, "accountsComplete": true},
        }),
    ));
    app.kind = solana::Kind::Tx;
    app.goto(Screen::Overview);
    let screen = render(&mut app, 120, 34);
    assert!(
        screen.contains("4AvpokDPwAV5MBwY4VahxddcDF9AHJHCDbpbUdfUpjWa"),
        "{screen}"
    );
    assert!(screen.contains("holds 2.5000 SOL now (live)"), "{screen}");
}

#[test]
fn the_cache_round_trips_and_evicts() {
    let value = serde_json::json!({"result": {"slot": 7}});
    solana::store("test-cache", "roundtrip", &value).unwrap();
    assert_eq!(solana::load("test-cache", "roundtrip"), Some(value));
    solana::evict("test-cache", "roundtrip");
    assert_eq!(solana::load("test-cache", "roundtrip"), None);
}

#[test]
#[ignore = "network"]
fn fetches_and_caches_from_mainnet() {
    let signature = "32A7NyijRbsu3x6DVt1aKJwhPo27PHWSqgxKe54n2xdjUS68XKMkbhnYivyEjnWZ4gU5TxjgRVQcGLmeh6oP8YhX";
    let value = solana::fetch("mainnet", signature).unwrap();
    let tx = solana::parse(signature, "mainnet", &value);
    assert!(!tx.nodes.is_empty());
    assert!(tx.cu > 0);
    assert!(solana::cached("mainnet").contains(&signature.to_string()));
}

/// A finding standing in for one validate.rs would produce.
fn finding(kind: validate::FindingKind, index: usize, role: &str, level: validate::Level) -> validate::Finding {
    validate::Finding {
        index,
        role: role.to_string(),
        key: format!("Key{index}"),
        kind,
        level,
        message: "something is wrong".to_string(),
        expected: Some(format!("want{index}")),
        actual: Some(format!("got{index}")),
    }
}

fn seeds_failure() -> diagnose::Failure {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    diagnose::failure(&json!({"InstructionError": [0, {"Custom": 2006}]}), &nodes, &[], 0, 0).unwrap()
}

#[test]
fn anchor_codes_only_explain_programs_patp_records_as_anchor() {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let seeds = json!({"InstructionError": [0, {"Custom": 2006}]});
    let program = {
        let failure = diagnose::failure(&seeds, &nodes, &[], 0, 0).unwrap();
        nodes[failure.node.unwrap()].program.clone()
    };
    let headline = |kind: &str| {
        workspace::use_text(&format!("[idl.kind]\n{program} = \"{kind}\"\n"));
        diagnose::failure(&seeds, &nodes, &[], 0, 0).unwrap().headline
    };

    assert_eq!(headline("anchor"), "ConstraintSeeds");
    assert_eq!(headline("anchor-legacy"), "ConstraintSeeds");
    // A Shank program's 2006 is its own enum's entry, not Anchor's.
    assert_eq!(headline("shank"), "custom program error 2006");
    assert_eq!(headline("codama"), "custom program error 2006");

    // Nothing recorded: most programs are Anchor, so read it as one.
    workspace::use_text("");
    assert_eq!(
        diagnose::failure(&seeds, &nodes, &[], 0, 0).unwrap().headline,
        "ConstraintSeeds"
    );
}

#[test]
fn anchor_tsv_is_wellformed() {
    let rows: Vec<(u32, errors::Known)> = anchor::rows().collect();
    assert_eq!(rows.len(), 77, "anchor-lang 0.32.2 declares 77 error codes");

    for (code, known) in &rows {
        assert!(!known.name.is_empty(), "{code} has no name");
        assert!(!known.message.is_empty(), "{code} has no message");
    }
    let codes: Vec<u32> = rows.iter().map(|(code, _)| *code).collect();
    let mut sorted = codes.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(codes, sorted, "codes must be ascending with no duplicates");

    // One row per documented range, so a half-finished regeneration is caught.
    for code in [103, 1002, 1500, 2039, 2506, 3017, 4102, 5000] {
        assert!(codes.contains(&code), "missing code {code}");
    }
    assert_eq!(anchor::lookup(2006).unwrap().class, Some(errors::Class::Seeds));
}

#[test]
fn setup_errors_are_told_apart_from_test_failures() {
    // rustc: the headline and the line it points at.
    let rustc = "\
   Compiling vault v0.1.0
error[E0308]: mismatched types
   --> programs/vault/src/lib.rs:42:9
    |
42  |         Ok(1)
error[E0425]: cannot find value `bump`
error: could not compile `vault` (lib) due to 2 previous errors
";
    let found = suite::setup_error(rustc).expect("a failed build");
    assert_eq!(found.headline, "error[E0308]: mismatched types");
    assert_eq!(found.location.as_deref(), Some("programs/vault/src/lib.rs:42:9"));
    assert_eq!(found.stage, suite::Stage::Compile);
    assert_eq!(found.count, 2, "the cargo summary line is not an error of its own");

    // rustc's parse errors have no code, and its own summary is not an error.
    let syntax =
        "error: expected expression, found `)`\n  --> src/lib.rs:7:14\nerror: aborting due to 1 previous error\n";
    let found = suite::setup_error(syntax).expect("a syntax error is a failed build");
    assert_eq!(found.headline, "error: expected expression, found `)`");
    assert_eq!(found.location.as_deref(), Some("src/lib.rs:7:14"));
    assert_eq!(found.count, 1);

    // tsc carries the path inside the error line, so there is no `-->`.
    let tsc = "tests/vault.ts:12:5 - error TS2345: Argument of type 'number' is not assignable.\n";
    let found = suite::setup_error(tsc).expect("a failed ts build");
    assert!(found.headline.contains("error TS2345"), "{}", found.headline);
    assert_eq!(found.location, None);

    // anchor's own CLI failures, and exceptions thrown while the tests load:
    // the suite never ran, but nothing failed to compile.
    let anchor = suite::setup_error("Error: Unable to read keypair file\n").expect("anchor stopped");
    assert_eq!(anchor.headline, "Error: Unable to read keypair file");
    assert_eq!(anchor.stage, suite::Stage::Startup);
    let thrown = "Error: Account does not exist\n    at Object.<anonymous> (tests/vault.ts:9:11)\n";
    assert_eq!(suite::setup_error(thrown).map(|e| e.stage), Some(suite::Stage::Startup));

    // A suite that ran and failed is not a build error: blaming the build
    // would point the user at the wrong file entirely.
    let ran = "\
running 2 tests
test vault::withdraw_fails ... FAILED
test result: FAILED. 1 passed; 1 failed
error: test failed, to rerun pass `-p vault --lib`
";
    assert!(
        suite::setup_error(ran).is_none(),
        "the suite ran, so this is a test failure"
    );

    let mocha = "  vault\n    ✔ initializes\n  1 passing (2s)\n  1 failing\n";
    assert!(suite::setup_error(mocha).is_none(), "mocha ran");

    // A clean run with nothing to report.
    assert!(suite::setup_error("   Compiling vault v0.1.0\n    Finished\n").is_none());
}

#[test]
fn runtime_tsv_is_wellformed() {
    let rows: Vec<errors::Known> = errors::solana::runtime_rows().collect();
    assert_eq!(rows.len(), 89, "the two runtime error enums declare 89 variants");

    for row in &rows {
        assert!(!row.name.is_empty(), "a row has no name");
        assert!(
            !row.message.is_empty() || !row.help.is_empty(),
            "{} says nothing at all",
            row.name
        );
    }
    let names: Vec<&str> = rows.iter().map(|row| row.name).collect();
    let mut unique = names.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        names.len(),
        unique.len(),
        "a name resolves to one row, so no duplicates"
    );

    // The structured codes are resolved against the program's own table, so a
    // row for them would shadow the real diagnosis.
    for shadow in ["Custom", "InstructionError"] {
        assert!(!names.contains(&shadow), "{shadow} must not have a row");
    }

    // The names the code matches on by hand. A typo here is silent: the lookup
    // just stops matching, which is how `ComputeBudgetExceeded` survived.
    for matched in ["MissingRequiredSignature", "ComputationalBudgetExceeded"] {
        assert!(names.contains(&matched), "{matched} is matched in code but has no row");
    }

    // One from each enum, so a half-finished regeneration is caught.
    for name in [
        "BlockhashNotFound",
        "AlreadyProcessed",
        "NotEnoughAccountKeys",
        "InvalidSeeds",
    ] {
        assert!(names.contains(&name), "missing {name}");
    }
    let seeds = rows.iter().find(|row| row.name == "InvalidSeeds").unwrap();
    assert_eq!(seeds.class, Some(errors::Class::Seeds));
    assert!(seeds.help.contains("re-derive the PDA"));
}

#[test]
fn every_class_has_tokens_and_help() {
    for &class in errors::Class::ALL {
        assert!(!class.tokens().is_empty(), "{class:?} has no vocabulary");
        assert!(!class.help().is_empty(), "{class:?} has no help");
        assert_eq!(errors::Class::from_name(&format!("{class:?}")), Some(class));
    }
}

#[test]
fn class_match_is_deterministic_and_conservative() {
    use errors::Class::*;

    // Real SPL Token / Token-2022 / DeFi error names. None means the matcher
    // must stay silent: no diagnosis beats a confidently wrong fix.
    let cases: &[(&str, Option<errors::Class>)] = &[
        ("OwnerMismatch", Some(WrongOwner)),
        ("InvalidOwner", Some(WrongOwner)),
        ("InvalidMint", Some(Mint)),
        ("MintMismatch", Some(Mint)),
        ("UninitializedState", Some(Uninitialized)),
        ("AlreadyInUse", Some(Already)),
        ("NotRentExempt", Some(Rent)),
        ("AccountFrozen", Some(Paused)),
        ("Overflow", Some(Overflow)),
        ("InvalidInstruction", Some(Instruction)),
        ("InvalidNumberOfProvidedSigners", Some(NotSigner)),
        ("InsufficientFunds", Some(Insufficient)),
        ("SlippageToleranceExceeded", Some(Slippage)),
        ("StaleOracle", Some(Expired)),
        ("Unauthorized", Some(Unauthorized)),
        ("SeedsMismatch", Some(Seeds)),
        ("InvalidPda", Some(Seeds)),
        ("AccountNotWritable", Some(NotWritable)),
        // `already` outscores `init`, so the opposite condition is not suggested.
        ("AlreadyInitialized", Some(Already)),
        // `balance` is not an Insufficient trigger, or this would false-match.
        ("NonNativeHasBalance", None),
        // Mint and Decimals tie, and a tie is ambiguous rather than a coin flip.
        ("MintDecimalsMismatch", None),
        ("FixedSupply", None),
        ("NativeNotSupported", None),
        ("InvalidState", None),
        ("Zork", None),
    ];
    for (name, want) in cases {
        assert_eq!(errors::classify_name(name), *want, "{name}");
    }
}

#[test]
fn notes_dedupe_by_identity_keeping_the_highest_tier() {
    use diagnose::{DiagnosticId, LogId, Note, Tier};

    let mut notes = vec![
        Note::new(DiagnosticId::Log(LogId::CuExceeded), Tier::Help, "help wording".into()),
        Note::new(DiagnosticId::Log(LogId::CuExceeded), Tier::Fix, "fix wording".into()),
        Note::new(DiagnosticId::Log(LogId::Slippage), Tier::Note, "other".into()),
    ];
    diagnose::finalize(&mut notes);

    assert_eq!(notes.len(), 2, "one id, one note");
    let same = notes
        .iter()
        .find(|n| n.id == DiagnosticId::Log(LogId::CuExceeded))
        .unwrap();
    assert_eq!(same.tier, Tier::Fix, "the more specific tier survives");

    // Idempotent, so calling it at every collection boundary is safe.
    let before: Vec<String> = notes.iter().map(|n| n.id.to_string()).collect();
    diagnose::finalize(&mut notes);
    assert_eq!(before, notes.iter().map(|n| n.id.to_string()).collect::<Vec<_>>());
}

#[test]
fn two_missing_signers_both_survive_deduplication() {
    use validate::{FindingKind, Level};

    let mut failure = seeds_failure();
    let findings = [
        finding(FindingKind::NotSigner, 1, "payer", Level::Error),
        finding(FindingKind::NotSigner, 4, "authority", Level::Error),
    ];
    diagnose::add_findings(&mut failure, 0, &findings);

    let signers = failure
        .notes
        .iter()
        .filter(|note| note.text.contains("payer") || note.text.contains("authority"))
        .count();
    assert_eq!(signers, 2, "two accounts, two notes — identity includes the slot");
}

#[test]
fn the_same_code_from_two_programs_is_two_identities() {
    use diagnose::DiagnosticId;

    let one = DiagnosticId::Program {
        program: "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA".into(),
        code: 6001,
    };
    let two = DiagnosticId::Program {
        program: "Vau1t11111111111111111111111111111111111".into(),
        code: 6001,
    };
    assert_ne!(one, two, "custom codes index each program's own enum");
    assert_eq!(one.to_string(), "token.6001");
    assert_eq!(two.to_string(), "custom.6001");
}

#[test]
fn findings_order_does_not_change_the_diagnosis() {
    use validate::{FindingKind, Level};

    let forward = [
        finding(FindingKind::PdaMismatch, 2, "vault", Level::Error),
        finding(FindingKind::BelowRent, 3, "payer", Level::Warn),
        finding(FindingKind::NotSigner, 1, "authority", Level::Error),
    ];
    let mut reversed = forward.clone();
    reversed.reverse();

    let render = |findings: &[validate::Finding]| {
        let mut failure = seeds_failure();
        diagnose::add_findings(&mut failure, 0, findings);
        failure
            .notes
            .iter()
            .map(|note| format!("{:?} {} {}", note.tier, note.id, note.text))
            .collect::<Vec<_>>()
    };
    assert_eq!(render(&forward), render(&reversed));
}

#[test]
fn evidence_promotes_inferred_advice_to_a_fix() {
    use validate::{FindingKind, Level};

    // A seeds failure corroborated by the derived PDA differing.
    let mut failure = seeds_failure();
    failure.notes.push(diagnose::Note::maybe(
        diagnose::DiagnosticId::Log(diagnose::LogId::ClassInferred),
        diagnose::Tier::Help,
        "inferred advice".into(),
    ));
    diagnose::add_findings(
        &mut failure,
        0,
        &[finding(FindingKind::PdaMismatch, 2, "vault", Level::Error)],
    );

    let inferred = failure
        .notes
        .iter()
        .find(|note| note.id == diagnose::DiagnosticId::Log(diagnose::LogId::ClassInferred))
        .unwrap();
    assert_eq!(
        inferred.confidence,
        diagnose::Confidence::Certain,
        "on-chain evidence turns the guess into a fact"
    );
    let fix = failure
        .notes
        .iter()
        .find(|note| matches!(note.id, diagnose::DiagnosticId::Finding { .. }))
        .unwrap();
    assert_eq!(fix.tier, diagnose::Tier::Fix);
    assert_eq!(fix.expected.as_deref(), Some("want2"));

    // A guess from some other source is not corroborated by this finding, so
    // one piece of evidence must not stamp "certain" on unrelated advice.
    let mut mixed = seeds_failure();
    mixed.notes.push(diagnose::Note::maybe(
        diagnose::DiagnosticId::Log(diagnose::LogId::ClassInferred),
        diagnose::Tier::Help,
        "advice the finding confirms".into(),
    ));
    mixed.notes.push(diagnose::Note::maybe(
        diagnose::DiagnosticId::Log(diagnose::LogId::ProgramPanic),
        diagnose::Tier::Help,
        "advice the finding says nothing about".into(),
    ));
    diagnose::add_findings(
        &mut mixed,
        0,
        &[finding(FindingKind::PdaMismatch, 2, "vault", Level::Error)],
    );

    let by_id = |id| {
        mixed
            .notes
            .iter()
            .find(|note| note.id == diagnose::DiagnosticId::Log(id))
            .unwrap()
            .confidence
    };
    assert_eq!(by_id(diagnose::LogId::ClassInferred), diagnose::Confidence::Certain);
    assert_eq!(by_id(diagnose::LogId::ProgramPanic), diagnose::Confidence::Likely);

    // Uncorroborated, the same advice stays hedged.
    let mut alone = seeds_failure();
    alone.notes.push(diagnose::Note::maybe(
        diagnose::DiagnosticId::Log(diagnose::LogId::ClassInferred),
        diagnose::Tier::Help,
        "inferred advice".into(),
    ));
    diagnose::add_findings(
        &mut alone,
        0,
        &[finding(FindingKind::BelowRent, 3, "payer", Level::Warn)],
    );
    let still = alone
        .notes
        .iter()
        .find(|note| note.id == diagnose::DiagnosticId::Log(diagnose::LogId::ClassInferred))
        .unwrap();
    assert_eq!(still.confidence, diagnose::Confidence::Likely);
}

#[test]
fn the_diagnosis_renders_in_a_fixed_order() {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let logs = vec![
        "Program log: panicked at 'attempt to subtract with overflow'".to_string(),
        "Program log: Transfer: insufficient lamports 890880, need 2039280".to_string(),
    ];
    let failure = diagnose::failure(
        &json!({"InstructionError": [0, "ProgramFailedToComplete"]}),
        &nodes,
        &logs,
        200_000,
        200_000,
    )
    .unwrap();

    let order: Vec<String> = failure
        .notes
        .iter()
        .map(|note| format!("{:?}/{:?}/{}", note.tier, note.confidence, note.id))
        .collect();
    assert_eq!(
        order,
        vec![
            "Help/Certain/runtime.ProgramFailedToComplete".to_string(),
            "Help/Certain/lamports.shortfall".to_string(),
            "Help/Certain/program.panic".to_string(),
        ],
        "tier then id, independent of which branch pushed first"
    );
}

#[test]
fn a_narrow_terminal_still_shows_the_whole_diagnosis() {
    let mut app = App::new("devnet".into());
    app.tx = Some(solana::parse("4vK9mP", "devnet", &constraint_fixture()));
    app.kind = solana::Kind::Tx;
    app.goto(Screen::Overview);

    // Width 60 forces notes to wrap; the panel is sized from the wrapped row
    // count, so nothing is cut off.
    let narrow = render(&mut app, 60, 40);
    assert!(narrow.contains("error[anchor.2006]"), "{narrow}");
    assert!(narrow.contains("re-derive"), "help survives wrapping:\n{narrow}");

    let wide = render(&mut app, 160, 40);
    assert!(wide.contains("7xKX9mPaRvQw1bNcTzWd4rYfG6hJ8uL2sE5vA3dC9kFq"));
}

#[test]
fn inferred_advice_renders_as_a_guess_not_an_instruction() {
    let mut app = App::new("devnet".into());
    app.tx = Some(solana::parse("4vK9mP", "devnet", &constraint_fixture()));
    app.kind = solana::Kind::Tx;
    let failure = app.tx.as_mut().unwrap().failure.as_mut().unwrap();
    failure.notes.push(diagnose::Note::maybe(
        diagnose::DiagnosticId::Log(diagnose::LogId::ClassInferred),
        diagnose::Tier::Help,
        "inferred from the name `InvalidOwner` — check which program owns the account you passed".into(),
    ));
    diagnose::finalize(&mut failure.notes);
    app.goto(Screen::Overview);

    let screen = render(&mut app, 140, 34);
    assert!(
        screen.contains("maybe — inferred from the name"),
        "a guess has to read as a guess:\n{screen}"
    );
    // The certain advice on the same diagnosis carries no hedge.
    assert!(screen.contains("= help: re-derive the PDA"), "{screen}");
}

#[test]
fn ai_context_carries_the_diagnosis_tree_and_accounts() {
    let tx = solana::parse("4vK9mP", "devnet", &constraint_fixture());
    let context = ai::markdown(&tx);

    assert!(context.starts_with("Help me debug why this Solana transaction failed."));
    assert!(
        context.contains("`4vK9mP`"),
        "the signature is what an agent looks up:\n{context}"
    );
    assert!(context.contains("error[anchor.2006]: ConstraintSeeds"), "{context}");
    assert!(
        context.contains("- program: `Vau1t11111111111111111111111111111111111`"),
        "the failing program:\n{context}"
    );
    // The notes keep their tiers, so a fix does not read as a guess.
    assert!(context.contains("- help: re-derive the PDA"), "{context}");
    assert!(context.contains("4000 CU"), "the tree carries compute:\n{context}");
    assert!(
        context.contains("AnchorError thrown in"),
        "the failing frame's logs:\n{context}"
    );
    assert!(context.contains("signer, writable"), "the account roles:\n{context}");
}

/// Compute Budget, a successful instruction with a CPI, then the failing one,
/// handed System, Token and a sysvar it never touches.
fn busy_fixture() -> serde_json::Value {
    const VAULT: &str = "Vau1t11111111111111111111111111111111111";
    const MEMO: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";
    json!({"result": {
        "slot": 1u64,
        "meta": {
            "err": {"InstructionError": [2, {"Custom": 2006}]},
            "fee": 5000u64,
            "computeUnitsConsumed": 9000u64,
            "preBalances": [10u64, 0, 0, 0, 0, 0, 0, 0, 0],
            "postBalances": [10u64, 0, 0, 0, 0, 0, 0, 0, 0],
            "innerInstructions": [{"index": 1, "instructions": [{"programIdIndex": 7, "accounts": [0], "data": ""}]}],
            "logMessages": [
                "Program ComputeBudget111111111111111111111111111111 invoke [1]",
                "Program ComputeBudget111111111111111111111111111111 success",
                format!("Program {MEMO} invoke [1]"),
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
                "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA success",
                format!("Program {MEMO} success"),
                format!("Program {VAULT} invoke [1]"),
                "Program log: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.",
                format!("Program {VAULT} consumed 4000 of 200000 compute units"),
                format!("Program {VAULT} failed: custom program error: 0x7d6")
            ]
        },
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 7},
            "accountKeys": [
                "Payer1111", "VaultPda11", "Mint11111",
                "11111111111111111111111111111111", "SysvarRent111111111111111111111111111111111",
                "ComputeBudget111111111111111111111111111111", MEMO,
                "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", VAULT
            ],
            "instructions": [
                {"programIdIndex": 5, "accounts": [], "data": ""},
                {"programIdIndex": 6, "accounts": [0], "data": ""},
                {"programIdIndex": 8, "accounts": [0, 1, 2, 3, 4, 7], "data": ""}
            ]
        }}
    }})
}

#[test]
fn ai_context_keeps_only_the_failing_instruction() {
    let tx = solana::parse("5xQ", "devnet", &busy_fixture());
    let context = ai::markdown(&tx);
    let tree = context
        .split("## Call tree")
        .nth(1)
        .unwrap()
        .split("## ")
        .next()
        .unwrap();

    assert!(!tree.contains("ComputeBudget"), "its limit is in the header:\n{tree}");
    assert!(tree.contains("— ok"), "a passing instruction keeps one line:\n{tree}");
    assert!(!tree.contains("Tokenkeg"), "its CPIs are dropped:\n{tree}");
    assert!(tree.contains("<-- failed here"), "{tree}");

    let accounts = context.split("## Accounts").nth(1).unwrap();
    for kept in ["Payer1111", "VaultPda11", "Mint11111"] {
        assert!(
            accounts.contains(kept),
            "{kept} is what the instruction works on:\n{accounts}"
        );
    }
    for dropped in ["11111111111111111111111111111111`", "SysvarRent", "Tokenkeg"] {
        assert!(
            !accounts.contains(dropped),
            "{dropped} is readonly plumbing:\n{accounts}"
        );
    }
}

#[test]
fn agent_script_quotes_paths_for_sh() {
    let script = ai::script("codex exec", "/work/it's here", "/tmp/panic-context.md");
    // A `'` in the directory must not end the quoted path early.
    assert!(script.contains("cd '/work/it'\\''s here'\n"), "{script}");
    // The agent's own arguments stay words; the context is one quoted argument.
    assert!(
        script.contains("exec codex exec \"$(cat '/tmp/panic-context.md')\""),
        "{script}"
    );
}

#[test]
fn uncased_error_names_terminate() {
    // word_end used to return `start` for alphanumerics that are neither upper
    // nor lower case, so tokenize looped forever pushing empty strings. Reachable
    // from any IDL or patp.toml error name.
    for name in ["中", "错误", "エラー", "שגיאה", "Ошибка", "Ошибка2"] {
        assert_eq!(errors::classify_name(name), None, "{name}");
    }
    // Mixed scripts still tokenize the part we understand.
    assert_eq!(errors::classify_name("中Owner"), Some(errors::Class::WrongOwner));
}

#[test]
fn cpi_pda_authorities_are_not_reported_as_missing_signers() {
    use crate::app::solana::{Account, Node, Status};

    let spec = |name: &str| idl::AccountSpec {
        name: name.to_string(),
        signer: true,
        writable: false,
        address: None,
        seeds: None,
        pda_program: None,
    };
    // A PDA is off-curve, so it can never be a transaction signer, but a
    // program can sign for it with invoke_signed. Both keys are verified by
    // idl::off_curve.
    let pda = "3sPq1aBxGv2kkR7ZLczdKJ2w7xkGk4trQJcM3pQWvNnT";
    let keypair = "7xKX9mPaRvQw1bNcTzWd4rYfG6hJ8uL2sE5vA3dC9kFq";
    let node = |depth: usize, key: &str| Node {
        program: "Prog1111111111111111111111111111111111111".to_string(),
        path: "1.0".to_string(),
        label: String::new(),
        depth,
        status: Status::Failed,
        error: None,
        cu: 0,
        self_cu: 0,
        accounts: vec![Account {
            key: key.to_string(),
            signer: false,
            writable: false,
        }],
        data: String::new(),
        name: None,
        children: 0,
        logs: 0..0,
    };

    let specs = [spec("authority")];
    assert!(
        validate::declared_findings(&specs, &node(1, pda)).is_empty(),
        "a CPI can sign for its own PDA"
    );
    assert!(
        !validate::declared_findings(&specs, &node(0, pda)).is_empty(),
        "at depth 0 there is no caller to sign for it"
    );
    assert!(
        !validate::declared_findings(&specs, &node(1, keypair)).is_empty(),
        "an on-curve key is a real keypair that had to sign"
    );
}

#[test]
fn bars_draw_eighths_and_diverge_from_zero() {
    use crate::ui::widgets::{delta_bar, smooth};
    let text = |spans: Vec<Span>| spans.iter().map(|s| s.content.to_string()).collect::<String>();
    assert_eq!(smooth(2.5), "██▌");
    assert_eq!(smooth(0.0), "");
    assert_eq!(text(delta_bar(1.0, 11)), "     │█████");
    assert_eq!(text(delta_bar(-1.0, 11)), "█████│");
    // A tiny nonzero change still shows, so it never reads as no change.
    assert_eq!(text(delta_bar(-0.001, 11)), "    █│");
}

#[test]
fn run_screen_counts_tests_and_renders_outcome() {
    use crate::ui::run::{Outcome, Run};
    let mut run = Run::new("anchor".into(), true);
    run.step("anchor: anchor test".into());
    for line in [
        "\x1b[32m    ✔ initializes (412ms)\x1b[0m",
        "    1) rejects a bad signer",
        "test tests::ok_path ... ok",
        "test tests::bad_path ... FAILED",
        "  1) suite",
        "\tindented",
    ] {
        run.log(line);
    }
    assert_eq!((run.passed, run.failed), (2, 1 + 1));
    assert_eq!(run.logs[0], "    ✔ initializes (412ms)");
    assert_eq!(run.logs[5], "    indented");

    run.finish(Outcome::Open {
        cluster: "localnet",
        key: "sig".into(),
        verdict: suite::Verdict::Failed(1),
        recording: Default::default(),
    });
    let mut term = Terminal::new(TestBackend::new(100, 24)).unwrap();
    term.draw(|f| crate::ui::run::draw(f, &run)).unwrap();
    let buffer = term.backend().buffer();
    let text: String = buffer.content.iter().map(|c| c.symbol()).collect();
    for expected in [
        "test · anchor",
        "2 passed",
        "SUITE OUTPUT",
        "1 failed transaction(s) on localnet",
        "Enter",
    ] {
        assert!(text.contains(expected), "missing {expected:?}");
    }
}

#[test]
fn custom_codes_without_an_idl_are_named_from_logs_and_tables() {
    // Pre-seeded so the unnamed case finds its stub and writes nothing.
    workspace::use_text("[errors.Vau1t11111111111111111111111111111111111]\n6001 = \"\"\n");
    let diagnose = |code: u32, program: &str, logs: &[&str]| {
        let program_logs: Vec<String> = std::iter::once(format!("Program {program} invoke [1]"))
            .chain(logs.iter().map(|line| format!("Program log: {line}")))
            .chain([format!("Program {program} failed: custom program error: {code:#x}")])
            .collect();
        let mut tx = solana::parse(
            "s",
            "localnet",
            &json!({"result": {
                "slot": 1u64,
                "meta": {
                    "err": {"InstructionError": [0, {"Custom": code}]},
                    "fee": 5000u64, "computeUnitsConsumed": 100u64,
                    "preBalances": [10u64, 1u64], "postBalances": [10u64, 1u64],
                    "innerInstructions": [], "logMessages": program_logs,
                },
                "transaction": {"message": {
                    "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 1},
                    "accountKeys": ["Auth1111", program],
                    "instructions": [{"programIdIndex": 1, "accounts": [0], "data": ""}]
                }}
            }}),
        );
        let mut failure = tx.failure.take().expect("failure");
        idl::name_custom_code(&mut failure, program, code, None, &tx.logs);
        failure
    };
    let vault = "Vau1t11111111111111111111111111111111111";

    // The AnchorError line names it, no IDL required.
    let failure = diagnose(
        6000,
        vault,
        &[
            "Instruction: Deposit",
            "AnchorError thrown in programs/vault/src/lib.rs:20. Error Code: ZeroAmount. Error Number: 6000. Error Message: deposit amount must be greater than zero.",
        ],
    );
    assert_eq!(failure.headline, "ZeroAmount");
    assert_eq!(failure.meaning, "deposit amount must be greater than zero");

    // A table we ship keeps its name instead of a generic guess.
    let failure = diagnose(
        1,
        "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
        &["Instruction: Transfer", "Error: insufficient funds"],
    );
    assert_ne!(failure.headline, "custom program error 1");

    // Unnamed anywhere: the program's own last words explain it.
    let failure = diagnose(
        6001,
        vault,
        &["Instruction: Withdraw", "vault is locked until slot 900"],
    );
    assert_eq!(failure.headline, "Anchor user error #1");
    assert_eq!(failure.meaning, "the program logged: vault is locked until slot 900");
}

#[test]
fn history_groups_test_runs_newest_first() {
    let mut app = App::new("tests".into());
    let entry = |key: &str, run| solana::Entry {
        kind: solana::Kind::Tx,
        key: key.to_string(),
        status: Some(solana::Status::Failed),
        detail: String::new(),
        run,
    };
    app.entries = vec![
        entry("2/deposit fails", Some(2)),
        entry("1/withdraw fails", Some(1)),
        entry("4GbWN1uNx2TH78dCtrZszmja1Jg6DW9F426S7QPt5uRa", None),
    ];
    let screen = render(&mut app, 120, 34);
    let at = |text: &str| screen.find(text).unwrap_or_else(|| panic!("no {text}:\n{screen}"));
    assert!(at("▾ test run 2") < at("deposit fails"), "{screen}");
    assert!(at("deposit fails") < at("▾ test run 1"), "{screen}");
    assert!(at("withdraw fails") < at("▾ earlier"), "{screen}");
    assert!(app.focus_nav, "a fresh launch starts in the history");
    assert!(!screen.contains("1/withdraw"), "the test name, not the key:\n{screen}");

    // Header rows shift the list, so the click for an entry sits on its own line.
    let line = screen.lines().position(|line| line.contains("withdraw fails")).unwrap() as u16;
    assert!(
        app.hits
            .iter()
            .any(|hit| hit.area.y == line && matches!(hit.click, Click::Entry(1))),
        "{screen}"
    );
}

#[test]
fn test_runs_share_one_file_and_never_overwrite() {
    let cluster = "test-runs-check";
    solana::evict(cluster, "runs");
    let tx = |code: u64| json!({"result": {"meta": {"err": {"InstructionError": [0, {"Custom": code}]}}}});
    let run = |cases: &[(&str, u64)]| {
        let cases = cases.iter().map(|(name, code)| (name.to_string(), tx(*code))).collect();
        solana::store_run(cluster, cases).unwrap()
    };

    assert_eq!(run(&[("deposit fails", 1)]), 1);
    // The same test failing again lands in a new run beside the old one.
    assert_eq!(run(&[("deposit fails", 2), ("withdraw fails", 3)]), 2);
    let code = |key: &str| {
        solana::load(cluster, key).unwrap()["result"]["meta"]["err"]["InstructionError"][1]["Custom"].clone()
    };
    assert_eq!(code("1/deposit fails"), 1);
    assert_eq!(code("2/deposit fails"), 2);

    let keys: Vec<String> = solana::entries(cluster).into_iter().map(|entry| entry.key).collect();
    assert_eq!(
        keys,
        ["2/deposit fails", "2/withdraw fails", "1/deposit fails"],
        "newest run first"
    );
    assert_eq!(solana::cached(cluster), ["runs"], "one file holds every run");
    solana::evict(cluster, "runs");
}

/// A simulated failure taken through the path `simulate_transaction` uses, from
/// the tap's capture to the agent JSON.
fn verdict(response: &Value) -> Value {
    let request = crate::suite::tap::SEND_REQUEST.as_bytes();
    let capture = crate::suite::tap::capture(request, response.to_string().as_bytes()).expect("a failure");
    let case = suite::captured(&capture).expect("a case");
    ai::json(&ai::analyze("simulation", "tests", &suite::transaction_json(&case)))
}

fn simulated(err: Value, logs: &[&str]) -> Value {
    verdict(&json!({"result": {"value": {"err": err, "logs": logs, "unitsConsumed": 1000}}}))
}

#[test]
fn agent_json_maps_each_diagnosis_to_an_action() {
    let program = "2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5";
    let invoke = format!("Program {program} invoke [1]");
    let failed = |why: &str| format!("Program {program} failed: {why}");
    let cases = [
        (
            simulated(
                json!("ComputationalBudgetExceeded"),
                &[
                    &invoke,
                    "Program log: Instruction: Swap",
                    &failed("exceeded CUs meter at BPF instruction"),
                ],
            ),
            "cu.exceeded",
            "raise_compute_and_retry",
            true,
        ),
        (
            simulated(
                json!({"InstructionError": [0, {"Custom": 6001}]}),
                &[
                    &invoke,
                    "Program log: slippage tolerance exceeded",
                    &failed("custom program error: 0x1771"),
                ],
            ),
            "slippage",
            "requote_and_retry",
            true,
        ),
        (
            simulated(
                json!({"InstructionError": [0, {"Custom": 1}]}),
                &[
                    &invoke,
                    "Transfer: insufficient lamports 100, need 500",
                    &failed("custom program error: 0x1"),
                ],
            ),
            "lamports.shortfall",
            "fund_account",
            false,
        ),
        (
            simulated(json!("AccountInUse"), &[]),
            "runtime.AccountInUse",
            "retry",
            true,
        ),
        (
            // An address that exists is not a lock: resending repeats it.
            simulated(
                json!({"InstructionError": [0, {"Custom": 0}]}),
                &[
                    &invoke,
                    "Allocate: account Address { .. } already in use",
                    &failed("custom program error: 0x0"),
                ],
            ),
            "account.in_use",
            "fix_transaction",
            false,
        ),
    ];
    for (out, diagnostic, action, retryable) in cases {
        assert_eq!(out["status"], "failed", "{out}");
        assert_eq!(out["diagnostic"], diagnostic, "{out}");
        assert_eq!(out["action"], action, "{out}");
        assert_eq!(out["retryable"], retryable, "{out}");
    }

    // The recorded preflight failure carries the instruction, its accounts and the fix.
    let out = verdict(&serde_json::from_str(crate::suite::tap::SEND_INSUFFICIENT_FUNDS).expect("json"));
    assert_eq!(out["instruction"], "Withdraw", "{out}");
    assert_eq!(out["program"], program);
    assert_eq!(out["accounts"].as_array().map(Vec::len), Some(2), "{out}");
    assert!(out["fix"].is_string(), "{out}");
    assert!(!out["logs"].as_array().expect("logs").is_empty());
}

#[test]
fn mcp_answers_requests_and_ignores_notifications() {
    let request = |method: &str| json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": {}});
    let tools = crate::mcp::handle(&request("tools/list")).expect("a reply");
    let names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        names,
        [
            "diagnose_transaction",
            "simulate_transaction",
            "explain_error",
            "inspect_account"
        ]
    );
    assert_eq!(tools["id"], 7);

    let init = crate::mcp::handle(&request("initialize")).expect("a reply");
    assert_eq!(init["result"]["serverInfo"]["name"], "panic");
    assert!(crate::mcp::handle(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).is_none());
    assert_eq!(
        crate::mcp::handle(&request("nope")).expect("a reply")["error"]["code"],
        -32601
    );

    // A missing argument is the tool's error, for the agent to read, not a protocol error.
    let call = json!({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "diagnose_transaction", "arguments": {}}});
    let reply = crate::mcp::handle(&call).expect("a reply");
    assert_eq!(reply["result"]["isError"], true);
}

#[test]
fn a_short_account_list_names_what_is_missing() {
    let tx = solana::parse("4vK9mP", "devnet", &constraint_fixture());
    let node = &tx.nodes[0];
    let specs = idl::account_specs(&json!([
        {"name": "authority", "signer": true},
        {"name": "vault", "writable": true},
        {"name": "mint"},
        {"name": "token_program"},
    ]));
    let findings = validate::declared_findings(&specs, node);
    assert_eq!(findings.len(), 1, "the gap, and nothing positional past it");
    let gap = &findings[0];
    assert_eq!(gap.kind, validate::FindingKind::AccountCount);
    assert_eq!(gap.level, validate::Level::Error);
    assert!(gap.message.contains("missing: mint, token_program"), "{}", gap.message);

    // And the runtime's own word for it is corroborated by the gap.
    let mut failure = diagnose::failure(
        &json!({"InstructionError": [0, "NotEnoughAccountKeys"]}),
        &tx.nodes,
        &tx.logs,
        0,
        0,
    )
    .unwrap();
    diagnose::add_findings(&mut failure, 0, &findings);
    let fix = failure
        .notes
        .iter()
        .find(|n| {
            matches!(
                n.id,
                diagnose::DiagnosticId::Finding {
                    kind: validate::FindingKind::AccountCount,
                    ..
                }
            )
        })
        .expect("promoted");
    assert_eq!(fix.tier, diagnose::Tier::Fix);
    assert!(fix.text.contains("missing: mint"), "{}", fix.text);
}

#[test]
fn account_state_corroborates_the_error_class() {
    use std::collections::HashMap;
    use validate::{Context, FindingKind, Level};

    let tx = solana::parse("4vK9mP", "devnet", &constraint_fixture());
    let node = &tx.nodes[0];
    let roles = vec!["authority".to_string(), "vault".to_string()];
    let with = |class| Context {
        class: Some(class),
        ..Default::default()
    };
    let kinds = |findings: &[validate::Finding]| findings.iter().map(|f| f.kind).collect::<Vec<_>>();

    // Nothing on chain at the vault's address, and the program said "not initialized".
    let empty: HashMap<String, solana::AccountState> = HashMap::new();
    let missing = validate::state_findings(
        node,
        &roles,
        &empty,
        |_| None,
        &with(errors::Class::Uninitialized),
        None,
    );
    assert_eq!(kinds(&missing), [FindingKind::Missing, FindingKind::Missing]);
    assert!(
        validate::state_findings(node, &roles, &empty, |_| None, &with(errors::Class::Seeds), None).is_empty(),
        "absence only means something when the error says so"
    );

    // A token account: mint, owner, balance 5, frozen.
    let mint = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
    let owner = "BdHB1RVLPXjs1yvH1Nt1rMW4nNzBjSuRtsvBh5zm8BBA";
    let mut data = vec![0u8; 165];
    data[0..32].copy_from_slice(&solana::bs58_decode(mint));
    data[32..64].copy_from_slice(&solana::bs58_decode(owner));
    data[64..72].copy_from_slice(&5u64.to_le_bytes());
    data[108] = 2;
    let mut state = HashMap::new();
    state.insert(
        "Vau1t111".to_string(),
        solana::AccountState {
            owner: solana::TOKEN.to_string(),
            lamports: 2_039_280,
            data: data.clone(),
        },
    );
    let rent = |_| Some(2_039_280);

    let wrong_mint = validate::state_findings(node, &roles, &state, rent, &with(errors::Class::Mint), None);
    let found = wrong_mint
        .iter()
        .find(|f| f.kind == FindingKind::TokenMint)
        .expect("the mint it holds");
    assert_eq!(found.actual.as_deref(), Some(mint));
    assert_eq!(found.role, "vault");
    assert!(
        wrong_mint
            .iter()
            .any(|f| f.kind == FindingKind::Frozen && f.level == Level::Warn)
    );

    let exists = validate::state_findings(node, &roles, &state, rent, &with(errors::Class::Already), None);
    let found = exists
        .iter()
        .find(|f| f.kind == FindingKind::Exists)
        .expect("it exists");
    assert!(found.message.contains("owned by Token Program"), "{}", found.message);

    // The wrong-owner case names the owner it found, and the one Anchor wanted.
    let context = Context {
        class: Some(errors::Class::WrongOwner),
        expected: Some("Vau1t11111111111111111111111111111111111".to_string()),
        actual: Some(solana::TOKEN.to_string()),
        account: None,
    };
    let owned = validate::state_findings(node, &roles, &state, rent, &context, None);
    let found = owned.iter().find(|f| f.kind == FindingKind::WrongOwner).expect("owner");
    assert_eq!(found.actual.as_deref(), Some("Token Program"));

    // A Token transfer of 10 from an account holding 5, signed by a stranger.
    let transfer = json!({"result": {
        "meta": {"err": {"InstructionError": [0, {"Custom": 1}]}, "logMessages": [
            "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [1]",
            "Program log: Instruction: Transfer",
            "Program log: Error: insufficient funds",
            "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA failed: custom program error: 0x1"
        ]},
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 1},
            "accountKeys": ["Stranger1", "Vau1t111", "Dest1111", "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"],
            "instructions": [{"programIdIndex": 3, "accounts": [1, 2, 0],
                "data": solana::bs58_encode(&[&[3u8][..], &10u64.to_le_bytes()[..]].concat())}]
        }}
    }});
    let mut tx = solana::parse("t", "devnet", &transfer);
    let node = &tx.nodes[0];
    let spent = validate::state_findings(node, &[], &state, rent, &with(errors::Class::Insufficient), None);
    let short = spent
        .iter()
        .find(|f| f.kind == FindingKind::TokenShortfall)
        .expect("shortfall");
    assert!(
        short.message.contains("holds 5 but the instruction moves 10"),
        "{}",
        short.message
    );
    let authority = spent
        .iter()
        .find(|f| f.kind == FindingKind::TokenOwner)
        .expect("authority");
    assert_eq!(authority.expected.as_deref(), Some(owner));
    assert_eq!(authority.actual.as_deref(), Some("Stranger1"));

    // Through the diagnosis: the shortfall is the fix, and the action is to fund.
    let failure = tx.failure.as_mut().unwrap();
    diagnose::add_findings(failure, 0, &spent);
    tx.findings = spent;
    let out = ai::json(&tx);
    assert_eq!(out["action"], "fund_account");
    assert_eq!(out["confidence"], "high");
    assert!(out["fix"].as_str().unwrap().contains("holds 5"), "{out}");
}

#[test]
fn panics_name_their_line_and_their_kind() {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let at = |logs: &[&str]| {
        diagnose::failure(
            &json!({"InstructionError": [0, "ProgramFailedToComplete"]}),
            &nodes,
            &logs.iter().map(|l| l.to_string()).collect::<Vec<_>>(),
            0,
            0,
        )
        .unwrap()
    };

    // New rustc: the location on one line, the message on the next.
    let new = at(&[
        "Program log: panicked at programs/vault/src/lib.rs:42:9:",
        "Program log: attempt to subtract with overflow",
    ]);
    assert_eq!(new.source.as_deref(), Some("programs/vault/src/lib.rs:42"));
    assert_eq!(new.class, Some(errors::Class::Overflow));
    let note = note_texts(&new).join(" | ");
    assert!(
        note.contains("at programs/vault/src/lib.rs:42: attempt to subtract with overflow"),
        "{note}"
    );

    // Old rustc: message first, quoted, then the location.
    let old =
        at(&["Program log: panicked at 'called `Option::unwrap()` on a `None` value', programs/vault/src/lib.rs:7:20"]);
    assert_eq!(old.source.as_deref(), Some("programs/vault/src/lib.rs:7"));
    assert_eq!(old.class, None);
    assert!(note_texts(&old).join(" ").contains("unwrap or expect failed"));

    // Stack and heap exhaustion have no panic line; they get their own ids.
    let stack = at(&["Program failed to complete: Access violation in stack frame 5 at address 0x200005ff8 of size 8"]);
    assert!(
        stack
            .notes
            .iter()
            .any(|n| n.id == diagnose::DiagnosticId::Log(diagnose::LogId::StackOverflow))
    );
    let heap = at(&["Program log: Error: memory allocation failed, out of memory"]);
    assert!(
        heap.notes
            .iter()
            .any(|n| n.id == diagnose::DiagnosticId::Log(diagnose::LogId::HeapExhausted))
    );
}

#[test]
fn a_cpi_failure_keeps_the_caller_and_its_names() {
    // The user's program calls Token, which fails: the diagnosis points at the
    // Token frame, but the agent needs the instruction it actually wrote.
    let value = json!({"result": {
        "meta": {"err": {"InstructionError": [0, {"Custom": 1}]}, "logMessages": [
            "Program Vau1t11111111111111111111111111111111111 invoke [1]",
            "Program log: Instruction: Withdraw",
            "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA invoke [2]",
            "Program log: Instruction: Transfer",
            "Program log: Error: insufficient funds",
            "Program TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA failed: custom program error: 0x1",
            "Program Vau1t11111111111111111111111111111111111 failed: custom program error: 0x1"
        ], "innerInstructions": [{"index": 0, "instructions": [
            {"programIdIndex": 3, "accounts": [1, 2, 0], "data": ""}
        ]}]},
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 2},
            "accountKeys": ["Auth1111", "Vau1t111", "Dest1111", "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", "Vau1t11111111111111111111111111111111111"],
            "instructions": [{"programIdIndex": 4, "accounts": [0, 1, 2, 3], "data": ""}]
        }}
    }});
    let tx = solana::parse("cpi", "devnet", &value);
    assert_eq!(tx.failure.as_ref().unwrap().node, Some(1), "the Token frame failed");
    let out = ai::json(&tx);
    assert_eq!(out["instruction"], "Transfer");
    assert_eq!(out["caller"]["instruction"], "Withdraw");
    assert_eq!(out["caller"]["instruction_path"], "1");
    assert_eq!(out["caller"]["program"], "Vau1t11111111111111111111111111111111111");
    assert!(ai::markdown(&tx).contains("Withdraw"));
}

#[test]
fn curated_help_covers_the_errors_agents_hit() {
    let anchor_help = |code: u32| anchor::lookup(code).map(|k| k.help).unwrap_or_default();
    for code in [2015, 2021, 2500, 2501, 2502, 3003, 3008] {
        assert!(!anchor_help(code).is_empty(), "anchor {code} has no help");
    }
    assert_eq!(anchor::lookup(3003).unwrap().class, Some(errors::Class::Layout));
    for name in [
        "InvalidAccountData",
        "AccountDataTooSmall",
        "PrivilegeEscalation",
        "AccountNotRentExempt",
        "MissingAccount",
    ] {
        let known = errors::solana::runtime(name).unwrap_or_else(|| panic!("{name} missing"));
        assert!(!known.help.is_empty(), "runtime {name} has no help");
    }
    assert_eq!(
        errors::solana::program(solana::TOKEN, 4).unwrap().class,
        Some(errors::Class::Unauthorized)
    );
}

#[test]
fn pdas_are_derived_under_the_program_the_idl_names() {
    // An ATA is a PDA of the Associated Token program, not of the program that
    // takes it: deriving it under the wrong program would flag every ATA.
    let owner = "BdHB1RVLPXjs1yvH1Nt1rMW4nNzBjSuRtsvBh5zm8BBA";
    let mint = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v";
    let (ata, _) = idl::find_program_address(
        &[
            &solana::bs58_decode(owner),
            &solana::bs58_decode(solana::TOKEN),
            &solana::bs58_decode(mint),
        ],
        &solana::bs58_decode(solana::ATA),
    )
    .unwrap();
    let ata = solana::bs58_encode(&ata);
    let value = json!({"result": {
        "meta": {"err": {"InstructionError": [0, {"Custom": 2006}]}, "logMessages": [
            format!("Program {owner} invoke [1]"),
            format!("Program {owner} failed: custom program error: 0x7d6"),
        ]},
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 0},
            "accountKeys": [owner, mint, ata],
            "instructions": [{"programIdIndex": 0, "accounts": [0, 1, 2], "data": ""}]
        }}
    }});
    let tx2 = solana::parse("ata", "devnet", &value);
    let specs = idl::account_specs(&json!([
        {"name": "owner", "signer": true},
        {"name": "mint"},
        {"name": "owner_ata", "pda": {
            "seeds": [
                {"kind": "account", "path": "owner"},
                {"kind": "const", "value": solana::bs58_decode(solana::TOKEN)},
                {"kind": "account", "path": "mint"}
            ],
            "program": {"kind": "const", "value": solana::bs58_decode(solana::ATA)}
        }}
    ]));
    assert!(
        validate::declared_findings(&specs, &tx2.nodes[0]).is_empty(),
        "the right ATA, derived under the ATA program"
    );
    // Without the program, the same seeds derive something else and it is flagged.
    let mut local = specs.clone();
    local[2].pda_program = None;
    assert_eq!(validate::declared_findings(&local, &tx2.nodes[0]).len(), 1);
}

#[test]
fn far_off_custom_codes_are_not_called_anchor_user_errors() {
    let nodes = solana::parse("s", "devnet", &fixture()).nodes;
    let failure = diagnose::failure(
        &json!({"InstructionError": [0, {"Custom": 0xa5000000u32}]}),
        &nodes,
        &[],
        0,
        0,
    )
    .unwrap();
    assert_eq!(failure.headline, "custom program error 2768240640");
    assert!(
        !note_texts(&failure).join(" ").contains("program-defined error"),
        "{:?}",
        note_texts(&failure)
    );
    let (name, _, _) = diagnose::infer_custom(0xa5000000, None);
    assert_eq!(name, "custom program error 2768240640");
    assert_eq!(anchor::user_code(6001), Some(1));
}

/// Diagnoses every pasted log in a questions file: `PANIC_CORPUS=in.json
/// PANIC_CORPUS_OUT=out.json cargo test corpus -- --ignored`.
#[test]
#[ignore = "corpus"]
fn corpus() {
    workspace::use_text("");
    let input = std::env::var("PANIC_CORPUS").expect("PANIC_CORPUS");
    let questions: Vec<Value> = serde_json::from_slice(&std::fs::read(input).unwrap()).unwrap();
    let results: Vec<Value> = questions
        .iter()
        .map(|q| {
            let cases = suite::cases(q["body"].as_str().unwrap_or_default());
            let verdicts: Vec<Value> = cases
                .iter()
                .map(|case| ai::json(&ai::analyze("corpus", "tests", &suite::transaction_json(case))))
                .collect();
            json!({"id": q["id"], "cases": verdicts})
        })
        .collect();
    std::fs::write(
        std::env::var("PANIC_CORPUS_OUT").unwrap(),
        serde_json::to_vec_pretty(&results).unwrap(),
    )
    .unwrap();
}

#[test]
fn pasted_error_text_is_diagnosed_without_logs() {
    let verdict = |text: &str| {
        let case = suite::cases(text)
            .pop()
            .unwrap_or_else(|| panic!("nothing read from {text:?}"));
        ai::json(&ai::analyze("text", "tests", &suite::transaction_json(&case)))
    };
    let simulation = verdict(
        "Error: failed to send transaction: Transaction simulation failed: Error processing Instruction 1: custom\nprogram error: 0x1771",
    );
    assert_eq!(simulation["diagnostic"], "custom.6001");
    assert_eq!(simulation["confidence"], "low", "no program, no name");
    assert!(simulation["fix"].as_str().unwrap().contains("error.logs"));

    let anchor = verdict(
        "Error: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.",
    );
    assert_eq!(anchor["diagnostic"], "anchor.2006");
    assert_eq!(anchor["error"]["account"], "vault");

    let printed = verdict("SendTransactionError: Error processing Instruction 0: incorrect program id for instruction");
    assert_eq!(printed["diagnostic"], "runtime.IncorrectProgramId");
    assert!(printed["fix"].as_str().unwrap().contains("Token-2022"));

    let json_err = verdict(r#"{ err: { InstructionError: [ 2, { Custom: 6001 } ] } }"#);
    assert_eq!(json_err["diagnostic"], "custom.6001");

    assert_eq!(
        verdict("RPC Error: Transaction simulation failed: Blockhash not found")["action"],
        "retry"
    );

    let junk = verdict(
        r#"'Program Vau1t11111111111111111111111111111111111 invoke [1]', 'Program Vau1t11111111111111111111111111111111111 failed: custom program error: 0x7d3'], 'unitsConsumed': 35830}"#,
    );
    assert_eq!(junk["diagnostic"], "anchor.2003", "{junk}");
}

#[test]
fn every_explain_page_is_whole_and_reachable() {
    use crate::app::errors::explain;
    for (id, name) in explain::index() {
        let page = explain::page(id).unwrap();
        assert!(
            page.starts_with(&format!("# error[{id}]: ")),
            "{id}: heading names another id"
        );
        assert!(!name.is_empty(), "{id}: no name in the heading");
        assert!(page.contains("## Common causes"), "{id}: no causes");
        assert!(page.contains("solana.stackexchange.com/q/"), "{id}: no sources");
        assert_eq!(explain::lookup(id).unwrap().0, id);
        assert_eq!(explain::lookup(name).unwrap().0, id, "{id}: not found by its name");
    }
    let id = |query: &str| explain::lookup(query).map(|(id, _)| id);
    assert_eq!(id("0x7d6"), Some("anchor.2006"));
    assert_eq!(id("2006"), Some("anchor.2006"));
    assert_eq!(
        id("Error processing Instruction 0: custom program error: 0x65"),
        Some("anchor.101")
    );
    assert_eq!(
        id("failed: incorrect program id for instruction"),
        Some("runtime.IncorrectProgramId")
    );
    assert_eq!(id("not an error"), None);

    // A diagnosis points at its page, the way rustc points at `--explain`.
    let case = suite::cases("Error: AnchorError caused by account: vault. Error Code: ConstraintSeeds. Error Number: 2006. Error Message: A seeds constraint was violated.").pop().unwrap();
    let tx = ai::analyze("text", "tests", &suite::transaction_json(&case));
    assert_eq!(ai::json(&tx)["explain"], "panic explain anchor.2006");
    assert!(ai::markdown(&tx).contains("run `panic explain anchor.2006`"));
}

#[test]
fn explain_pages_quote_each_error_exactly_as_it_is_logged() {
    use crate::app::errors::explain;
    for (id, name) in explain::index() {
        let page = explain::page(id).unwrap();
        let shows = page
            .split("## How it shows up")
            .nth(1)
            .and_then(|rest| rest.split("\n## ").next())
            .unwrap_or_else(|| panic!("{id}: no `How it shows up` section"));
        if let Some(code) = id.strip_prefix("anchor.") {
            let code: u32 = code.parse().unwrap();
            let known = anchor::lookup(code).unwrap_or_else(|| panic!("{id}: not in Anchor's table"));
            assert_eq!(name, known.name, "{id}: heading names another error");
            let line = format!(
                "Error Code: {}. Error Number: {code}. Error Message: {}.",
                known.name, known.message
            );
            assert!(
                shows.contains(&line),
                "{id}: log line differs from Anchor's\n  want: {line}"
            );
            assert!(
                shows.contains(&format!("custom program error: {code:#x}")),
                "{id}: wrong hex code"
            );
        } else {
            let variant = id.strip_prefix("runtime.").unwrap();
            assert!(errors::solana::runtime(variant).is_some(), "{id}: not a runtime error");
            assert_eq!(
                errors::solana::variant(name),
                Some(variant),
                "{id}: heading is not the runtime's text"
            );
            assert_eq!(
                errors::solana::variant(shows),
                Some(variant),
                "{id}: the quoted lines do not resolve to the error"
            );
        }

        // The counts add up: per cause, to the total, to the questions cited.
        let total: usize = page
            .split("From ")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("{id}: no `From N` total"));
        let causes: usize = page
            .lines()
            .filter(|line| line.trim_start().chars().next().is_some_and(|c| c.is_ascii_digit()) && line.contains("**"))
            .filter_map(|line| line.rsplit_once('(')?.1.strip_suffix(')')?.parse::<usize>().ok())
            .sum();
        let cited = page.matches("/q/").count();
        assert_eq!(causes, total, "{id}: causes add up to {causes}, the page says {total}");
        assert_eq!(cited, total, "{id}: cites {cited} questions, the page says {total}");
    }
}

#[test]
fn runtime_lines_that_name_the_account_reach_the_diagnosis() {
    let pasted = r#"logs: ["Program Vau1t11111111111111111111111111111111111 invoke [1]", "Program log: Instruction: Withdraw", "5Kd3NBUAdUnhyzenEwVLy9pBKxSwXvE9FMPyR4UKZvpe's writable privilege escalated", 'Program Vau1t11111111111111111111111111111111111 failed: Cross-program invocation with unauthorized signer or writable account']"#;
    let case = suite::cases(pasted).pop().expect("read");
    let out = ai::json(&ai::analyze("text", "tests", &suite::transaction_json(&case)));
    assert_eq!(out["diagnostic"], "runtime.PrivilegeEscalation");
    assert!(out["fix"].as_str().unwrap().contains("mark it mut"), "{out}");
    assert!(
        out["fix"]
            .as_str()
            .unwrap()
            .contains("5Kd3NBUAdUnhyzenEwVLy9pBKxSwXvE9FMPyR4UKZvpe"),
        "{out}"
    );
    assert_eq!(out["explain"], "panic explain runtime.PrivilegeEscalation");

    let missing = suite::cases("Program Vau1t11111111111111111111111111111111111 invoke [1]\nUnknown program 11111111111111111111111111111111\nProgram Vau1t11111111111111111111111111111111111 failed: An account required by the instruction is missing").pop().unwrap();
    let out = ai::json(&ai::analyze("text", "tests", &suite::transaction_json(&missing)));
    assert!(out["fix"].as_str().unwrap().contains("System Program"), "{out}");

    let panicked = suite::cases("Program Vau1t11111111111111111111111111111111111 invoke [1]\nProgram log: panicked at programs/vault/src/lib.rs:9:5:\nProgram log: attempt to add with overflow\nProgram Vau1t11111111111111111111111111111111111 failed: SBF program panicked").pop().unwrap();
    let out = ai::json(&ai::analyze("text", "tests", &suite::transaction_json(&panicked)));
    assert_eq!(out["error"]["id"], "runtime.ProgramFailedToComplete", "{out}");
}

/// Every file in `scenarios/` is an error as someone would paste it, with the
/// diagnosis and action panic should reach: `# expect: anchor.2006 fix_transaction`.
#[test]
fn scenarios_reach_their_expected_diagnosis() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios");
    let mut paths: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
    paths.retain(|path| path.extension().is_some_and(|ext| ext == "txt"));
    paths.sort();
    assert!(paths.len() >= 16, "scenarios went missing");
    let mut wrong = Vec::new();
    for path in paths {
        let text = std::fs::read_to_string(&path).unwrap();
        let expect = text
            .lines()
            .find_map(|line| line.strip_prefix("# expect: "))
            .expect("an expect line");
        let (diagnostic, action) = expect.split_once(' ').unwrap();
        let out = ai::json(&ai::read("localnet", &text).unwrap());
        if out["diagnostic"] != diagnostic || out["action"] != action {
            wrong.push(format!(
                "{}: got {} {}",
                path.display(),
                out["diagnostic"],
                out["action"]
            ));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

fn press(app: &mut App, key: KeyCode) {
    on_key(app, KeyEvent::from(key));
}

/// A passing token transfer from a test run, open in the TUI.
fn recorded_app(cluster: &str) -> App {
    let replay = crate::app::what_if::tests::transfer();
    let lab = crate::app::what_if::Lab::new(cluster, &replay, &Default::default()).unwrap();
    let landed = lab.open("").unwrap();
    let mut response = solana::load(cluster, &landed.signature).unwrap();
    response.as_object_mut().unwrap().remove("patp");
    solana::remember(cluster, "1/Transfer", response);
    let mut app = App::new(cluster.to_string());
    app.recording.replays.push(("1/Transfer".to_string(), replay));
    app.open_transaction("1/Transfer");
    app
}

#[test]
fn what_if_lists_what_succeeds_and_folds_the_rest() {
    let mut app = recorded_app("what-if-screen");
    assert!(render(&mut app, 120, 30).contains("w what if"));
    press(&mut app, KeyCode::Char('w'));
    let screen = render(&mut app, 120, 30);
    for expected in [
        "unchanged: ✓ passes",
        "still succeed",
        "#1.address = copy",
        "▸ ",
        "rejected",
    ] {
        assert!(screen.contains(expected), "missing {expected:?} in\n{screen}");
    }
    assert!(!screen.contains("#1 = frozen"), "rejected cases start folded");
    assert!(!screen.contains("ends differently"));

    // The fold opens in place, with each reason.
    press(&mut app, KeyCode::Char('G'));
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 120, 40);
    assert!(screen.contains("#1 = frozen"), "{screen}");
    render(&mut app, 40, 10);
}

#[test]
fn a_typed_what_if_opens_as_a_transaction_and_comes_back() {
    let mut app = recorded_app("what-if-typed");
    press(&mut app, KeyCode::Char('w'));
    press(&mut app, KeyCode::Char('e'));
    let Mode::Edit(text) = &mut app.mode else {
        panic!("a prompt")
    };
    assert!(text.contains(" = "), "starts from the selected edit: {text}");
    *text = "#1.data.amount = lots".to_string();
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Edit(_)), "a mistake keeps the text to fix");
    assert!(render(&mut app, 120, 30).contains("does not fit"));

    app.mode = Mode::Edit("#1.data.amount = 3, clock = +1d".to_string());
    press(&mut app, KeyCode::Enter);
    assert!(render(&mut app, 120, 30).contains("#1.data.amount = 3, clock = +1d"));

    press(&mut app, KeyCode::Enter);
    let result = app.tx().unwrap();
    assert_eq!(result.status, Status::Failed);
    assert!(result.failure.is_some(), "diagnosed like any other");
    assert!(app.screen == Screen::Overview);

    press(&mut app, KeyCode::Esc);
    assert!(app.screen == Screen::WhatIf);
    assert_eq!(app.tx().unwrap().signature, "1/Transfer");
    assert_eq!(source_amount(&mut app), Some(100), "the test's own state is back");
}

/// What the transfer's source holds, opened from the transaction on screen.
fn source_amount(app: &mut App) -> Option<u64> {
    let source = app.tx()?.accounts.iter().find(|a| a.writable && !a.signer)?.key.clone();
    app.account = None;
    app.drill_into_account(&source);
    let amount = app.account.as_ref().map(|account| solana::u64_at(&account.data, 64));
    press(app, KeyCode::Esc);
    amount
}

#[test]
fn a_what_if_never_changes_another_transaction() {
    let cluster = "what-if-apart";
    let mut app = recorded_app(cluster);
    // An older run's transaction on the same accounts, whose state is unknown.
    solana::remember(cluster, "0/Transfer", solana::load(cluster, "1/Transfer").unwrap());
    press(&mut app, KeyCode::Char('w'));
    app.mode = Mode::Edit("#1.data.amount = 7".to_string());
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);
    assert!(app.screen == Screen::Overview);
    assert_eq!(source_amount(&mut app), Some(100));

    press(&mut app, KeyCode::Char('w'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.tx().unwrap().signature, "what if #1.data.amount = 7");
    assert_eq!(source_amount(&mut app), Some(7), "a result shows what it ran with");
    app.open_transaction("0/Transfer");
    assert_eq!(source_amount(&mut app), None);
}

#[test]
fn a_recorded_transaction_shows_the_program_it_called() {
    let token = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
    let mut app = recorded_app("what-if-program");
    let account = json!({"lamports": 1, "owner": solana::SYSTEM, "executable": true, "data": ["", "base64"]});
    let program = crate::app::what_if::account(&account).unwrap();
    app.recording.programs.insert(token.parse().unwrap(), program);
    app.open_transaction("1/Transfer");
    app.drill_into_account(token);
    assert_eq!(app.message, "");
    assert_eq!(app.account.as_ref().unwrap().key, token);
}

#[test]
fn a_long_edit_keeps_its_end_and_its_error_in_view() {
    let mut app = recorded_app("what-if-long");
    press(&mut app, KeyCode::Char('w'));
    let accounts = &app.tx().unwrap().accounts;
    let edit = format!("#1.address = {}, #2.owner = {}xx", accounts[2].key, accounts[1].key);
    app.mode = Mode::Edit(edit);
    press(&mut app, KeyCode::Enter);
    let screen = render(&mut app, 80, 24);
    assert!(screen.contains("xx▏"), "{screen}");
    assert!(screen.contains("is not an address"), "{screen}");
}

#[test]
fn an_empty_edit_is_no_edit() {
    let mut app = recorded_app("what-if-empty");
    press(&mut app, KeyCode::Char('w'));
    app.mode = Mode::Edit("  ".to_string());
    press(&mut app, KeyCode::Enter);
    assert!(matches!(app.mode, Mode::Normal));
    assert!(app.what_if.as_ref().unwrap().typed.is_empty());
}

#[test]
fn what_if_says_when_there_is_nothing_to_replay() {
    let mut app = loaded();
    press(&mut app, KeyCode::Char('w'));
    assert!(app.message.contains("panic test"));
    assert!(app.screen != Screen::WhatIf);
}

#[test]
fn older_runs_keep_only_their_failures() {
    let cluster = "test-runs-passing";
    solana::evict(cluster, "runs");
    let run = |err: Value| {
        let tests = serde_json::Map::from_iter([("t".to_string(), json!({"result": {"meta": {"err": err}}}))]);
        solana::store_run(cluster, tests).unwrap()
    };
    run(json!("AccountInUse"));
    run(Value::Null);
    assert!(solana::load(cluster, "2/t").is_some());
    run(Value::Null);
    assert!(solana::load(cluster, "1/t").is_some(), "a failure stays");
    assert!(solana::load(cluster, "2/t").is_none(), "a pass goes with the next run");
    solana::evict(cluster, "runs");
}

/// The suite `panic test` runs below: one transaction that passes, then a
/// failure only its output tells.
#[test]
#[ignore = "run by a_failing_suite_is_never_reported_as_passing"]
fn stand_in_suite() {
    let url = std::env::args()
        .find(|arg| arg.starts_with("http://"))
        .expect("the tap");
    ureq::post(url)
        .header("Content-Type", "application/json")
        .send(suite::tap::SEND_REQUEST)
        .expect("sent");
    println!("{}", std::env::var("SUITE_PRINTS").expect("what it prints"));
    std::process::exit(1);
}

/// `run_suite` stores the run and reads the localnet url under HOME.
#[test]
#[ignore = "run by a_failing_suite_is_never_reported_as_passing, with a HOME of its own"]
fn a_failing_suite_in_its_own_home() {
    let (port, _) = suite::tap::tests::validator(|method| {
        let result = match method {
            "sendTransaction" => {
                json!("5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW")
            }
            _ => json!({"meta": {"err": null, "logMessages": ["Program log: Instruction: Initialize"]}}),
        };
        json!({"result": result}).to_string()
    });
    workspace::set_global("rpc", "localnet", &format!("http://127.0.0.1:{port}")).unwrap();
    let suite = std::env::current_exe().unwrap().to_string_lossy().to_string();
    let command = [&suite, "stand_in_suite", "--ignored", "--nocapture", suite::CLUSTER_ARG];
    let command = command.map(str::to_string).to_vec();
    let mut run = crate::ui::run::Run::new("anchor".to_string(), false);
    run.finish(crate::run_suite(
        &std::env::temp_dir(),
        suite::Framework::Anchor,
        command,
        &|_| {},
    ));

    if std::env::var("SUITE_PRINTS").unwrap().contains("AssertionError") {
        assert!(run.shows_logs(), "the output that says what failed stays on screen");
        return;
    }
    let app = crate::open_latest(&mut run).expect("a transaction");
    assert_eq!(app.tx().unwrap().status, Status::Failed, "opened a passing transaction");
}

#[test]
fn a_failing_suite_is_never_reported_as_passing() {
    let program = "2dMxE4PyZtESZXUzKktvUUUd27WoYyhs1Pb6L3aPYGf5";
    let outputs = [
        "  1 passing\n  1 failing\n  1) tracks the balance:\n  AssertionError: expected 5 to equal 6".to_string(),
        format!("Program {program} invoke [1]\nProgram {program} failed: custom program error: 0x1772"),
    ];
    for (index, output) in outputs.iter().enumerate() {
        let home = std::env::temp_dir().join(format!("panic-suite-{}-{index}", std::process::id()));
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["a_failing_suite_in_its_own_home", "--ignored", "--nocapture"])
            .env("HOME", &home)
            .env("SUITE_PRINTS", output)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&home);
        let said = String::from_utf8_lossy(&child.stdout) + String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "{output}\n---\n{said}"
        );
    }
}

#[test]
fn a_nonsense_depth_in_the_logs_is_survived() {
    let lines = |depth: &str| {
        vec![
            "Program Outer invoke [1]".to_string(),
            format!("Program Inner invoke [{depth}]"),
            "Program Inner failed: custom program error: 0x1".to_string(),
            "Program Outer failed: custom program error: 0x1".to_string(),
        ]
    };
    for (depth, inner) in [("0", 0), ("2", 1), ("99999999999999", 1)] {
        let value = json!({"result": {"meta": {"err": "x", "logMessages": lines(depth)}}});
        let depths: Vec<usize> = solana::parse("s", "c", &value).nodes.iter().map(|n| n.depth).collect();
        assert_eq!(depths, [0, inner], "invoke [{depth}]");
    }
}

#[test]
fn a_pasted_log_with_a_nonsense_depth_is_diagnosed() {
    let text = "Program A invoke [1]\nProgram B invoke [99999999999999]\nProgram A invoke [1]\n\
                Program A failed: custom program error: 0x1";
    assert_eq!(ai::read("nonsense-depth", text).unwrap().status, Status::Failed);
}

#[test]
fn a_list_longer_than_its_data_is_not_read() {
    let field = |name: &str, ty: Value| json!({"name": name, "type": ty});
    let program = idl::parse(&json!({"address": "x", "instructions": [{
        "name": "set", "discriminator": [7], "accounts": [],
        "args": [field("list", json!({"vec": "u16"})), field("next", json!("u8"))],
    }]}));
    let read = |data: &[u8]| {
        let args = idl::instruction(&program, data).unwrap().args;
        let args: Vec<String> = args
            .into_iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        (args.join(" "), idl::argument_slots(&program, data).len())
    };
    assert_eq!(read(&[7, 1, 0, 0, 0, 5, 0, 9]), ("list=[5] next=9".to_string(), 2));
    // Two promised, one and a half there: what follows can't be placed.
    assert_eq!(read(&[7, 2, 0, 0, 0, 5, 0, 9]), ("list=…".to_string(), 0));
    assert_eq!(read(&[7, 255, 255, 255, 255, 5, 0, 9]), ("list=…".to_string(), 0));
}

#[test]
fn an_idl_array_without_a_type_is_unknown() {
    let program = idl::parse(&json!({"address": "x", "instructions": [{
        "name": "set", "discriminator": [7], "accounts": [],
        "args": [{"name": "odd", "type": {"array": []}}],
    }]}));
    let unknown = idl::Type::Array(Box::new(idl::Type::Unknown), 0);
    assert_eq!(program.instructions[0].args[0].ty, unknown);
}

/// A pasted log of a program rejecting a pair of values.
fn rejected_pair(code: u32, left: &str, right: &str) -> solana::Tx {
    let text = format!(
        "Program Vau1t11111111111111111111111111111111111 invoke [1]\n\
         Program log: AnchorError thrown in programs/vault/src/lib.rs:9. Error Code: Named. Error Number: {code}. Error Message: no.\n\
         Program log: Left: {left}\nProgram log: Right: {right}\n\
         Program Vau1t11111111111111111111111111111111111 failed: custom program error: {code:#x}"
    );
    ai::read("tests", &text).unwrap()
}

/// The diagnosis as copied for an AI, and as the overview draws it.
fn shown(tx: solana::Tx) -> (String, String) {
    let copied = ai::markdown(&tx);
    let mut app = App::new(tx.cluster.clone());
    app.tx = Some(tx);
    app.kind = solana::Kind::Tx;
    app.goto(Screen::Overview);
    (copied, render(&mut app, 130, 40))
}

#[test]
fn only_an_equality_check_has_an_expected_side() {
    // The program's own error, and Anchor's `require_gte!` without one.
    for code in [6001, 2506] {
        let (copied, screen) = shown(rejected_pair(code, "75", "76"));
        let rows = "- fix: the program compared two values and rejected them\n  left   75\n  right  76\n";
        assert!(copied.contains(rows), "{copied}");
        for row in [
            "= fix:  the program compared two values and rejected them",
            "           left   75 ",
            "           right  76 ",
        ] {
            assert!(screen.contains(row), "missing {row:?} in\n{screen}");
        }
        assert!(!screen.contains("expected"), "{screen}");
    }
    // `require_gt!` rejects equal values, so they are worth showing.
    let (copied, _) = shown(rejected_pair(6001, "7", "7"));
    assert!(copied.contains("\n  left   7\n  right  7\n"), "{copied}");

    let (copied, screen) = shown(rejected_pair(2006, "253", "254"));
    assert!(copied.contains("differs from the one passed — expected `254`, got `253`"));
    assert!(screen.contains("           expected 254"), "{screen}");
    assert!(screen.contains("           actual   253"), "{screen}");
}

/// The key of account `n` in [`rejected`].
fn numbered(n: u8) -> String {
    solana::bs58_encode(&[n; 32])
}

/// Shows accounts as the ones a transaction on `tests` ran against.
fn show(accounts: &[(String, Value)]) {
    solana::show_accounts(("tests".to_string(), accounts.iter().cloned().collect()));
}

fn held_account(owner: &str, lamports: u64, data: &[u8]) -> Value {
    json!({"owner": owner, "lamports": lamports, "executable": false, "data": [solana::base64_encode(data), "base64"]})
}

/// What a program says when `redeem` or `swap` rejects `args`. The accounts are
/// the owner, a mint, then the token accounts `collateral`, `pool` and
/// `user_tokens` with these balances.
fn rejected(call: &str, args: &[u64], balances: [u64; 3], code: u32, logged: &[&str]) -> Value {
    let program = numbered(9);
    let amount = |name: &str| json!({"name": name, "type": "u64"});
    let named = ["owner", "mint", "collateral", "pool", "user_tokens"].map(|name| json!({"name": name}));
    solana::remember(
        "tests",
        &format!("idl-{program}"),
        json!({
            "address": program,
            "instructions": [
                {"name": "redeem", "discriminator": [1], "accounts": named, "args": [amount("amount")]},
                {"name": "swap", "discriminator": [2], "accounts": named, "args": [amount("amount_in"), amount("min_out")]},
            ],
            "errors": [{"code": 6000, "name": "Rejected", "msg": "no"}, {"code": 6002, "name": "NotEnoughLiquidity", "msg": "no"}],
        }),
    );
    let mut accounts = vec![
        (numbered(1), held_account(solana::SYSTEM, 1_000_000_000, &[])),
        (numbered(2), held_account(solana::TOKEN, 1_461_600, &[0; 82])),
    ];
    for (key, balance) in (3..).zip(balances) {
        // The last is a Token-2022 account, longer than the plain ones.
        let mut data = vec![0; if key == 5 { 170 } else { 165 }];
        data[64..72].copy_from_slice(&balance.to_le_bytes());
        let owner = if key == 5 { solana::TOKEN_2022 } else { solana::TOKEN };
        if key == 5 {
            data[165] = 2;
        }
        accounts.push((numbered(key), held_account(owner, 2_100_000, &data)));
    }
    accounts.push((program.clone(), Value::Null));
    show(&accounts);

    let mut data = vec![if call == "redeem" { 1 } else { 2 }];
    data.extend(args.iter().flat_map(|arg| arg.to_le_bytes()));
    let mut logs = vec![format!("Program {program} invoke [1]")];
    logs.extend(logged.iter().map(|line| format!("Program log: {line}")));
    logs.push(format!("Program {program} failed: custom program error: {code:#x}"));
    let keys: Vec<String> = accounts.into_iter().map(|(key, _)| key).collect();
    json!({"result": {
        "meta": {"err": {"InstructionError": [0, {"Custom": code}]}, "logMessages": logs},
        "transaction": {"message": {
            "header": {"numRequiredSignatures": 1, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 2},
            "accountKeys": keys,
            "instructions": [{"programIdIndex": 5, "accounts": [0, 1, 2, 3, 4], "data": solana::bs58_encode(&data)}],
        }},
    }})
}

#[test]
fn a_logged_pair_is_named_when_one_balance_and_one_argument_fit() {
    let see = |value: &Value| shown(ai::analyze("t", "tests", value));
    let (copied, screen) = see(&rejected(
        "redeem",
        &[500],
        [100, 425, 75],
        6002,
        &["Left: 425", "Right: 500"],
    ));
    let named = "pool holds 425 but redeem asks for 500, short by 75";
    assert!(copied.contains(&format!("- fix: {named}\n")), "{copied}");
    assert!(screen.contains(&format!("= fix:  {named} ")), "{screen}");
    assert!(!screen.contains("left"), "{screen}");

    // Written the other way round, and not short.
    let (copied, _) = see(&rejected(
        "redeem",
        &[300],
        [100, 500, 75],
        6000,
        &["Left: 300", "Right: 500"],
    ));
    assert!(
        copied.contains("- fix: pool holds 500 and redeem asks for 300\n"),
        "{copied}"
    );

    for (why, call, args, balances, left, right) in [
        ("76 is no argument", "redeem", &[1][..], [100, 425, 75], 75, 76),
        ("two accounts hold 425", "redeem", &[500], [425, 425, 75], 425, 500),
        (
            "either could be the balance",
            "swap",
            &[500, 425],
            [425, 500, 75],
            425,
            500,
        ),
        ("the sides are equal", "redeem", &[425], [100, 425, 75], 425, 425),
    ] {
        let logged = [format!("Left: {left}"), format!("Right: {right}")];
        let (copied, _) = see(&rejected(
            call,
            args,
            balances,
            6000,
            &logged.each_ref().map(String::as_str),
        ));
        assert!(
            copied.contains(&format!("\n  left   {left}\n  right  {right}\n")),
            "{why}: {copied}"
        );
        assert!(!copied.contains("asks for"), "{why}: {copied}");
    }
}

#[test]
fn an_error_without_values_lists_the_amounts() {
    let see = |value: &Value| shown(ai::analyze("t", "tests", value));
    let (copied, screen) = see(&rejected("redeem", &[101], [100, 425, 175], 6000, &[]));
    let rows = [
        "the amounts before it ran",
        "redeem        amount  = 101",
        "collateral    balance = 100  likely short",
        "pool          balance = 425",
        "user_tokens   balance = 175",
    ];
    assert!(copied.contains(&format!("- note: {}\n", rows.join("\n  "))), "{copied}");
    assert!(screen.contains("= note: the amounts before it ran"), "{screen}");
    for row in &rows[1..] {
        assert!(
            screen.contains(&format!("           {row} ")),
            "missing {row:?} in\n{screen}"
        );
    }

    // Two are below it, or two arguments to be below: no verdict.
    let (copied, _) = see(&rejected("redeem", &[101], [100, 425, 75], 6002, &[]));
    assert!(copied.contains("  collateral    balance = 100\n"), "{copied}");
    let (copied, _) = see(&rejected("swap", &[101, 1], [100, 425, 175], 6000, &[]));
    assert!(
        copied.contains("  swap          amount_in = 101\n  swap          min_out   = 1\n"),
        "{copied}"
    );
    assert!(!copied.contains("likely short"), "{copied}");
}

#[test]
fn a_landed_transaction_gets_no_amounts_from_accounts_as_they_are_now() {
    let mut value = rejected("redeem", &[101], [100, 425, 175], 6000, &[]);
    value["result"]["meta"]["preBalances"] = json!([1_000_000_000, 0, 0, 0, 0, 0]);
    let report = |value: &Value| ai::markdown(&ai::analyze("t", "tests", value));
    assert!(report(&value).contains("the amounts before it ran"), "recorded");

    // Not this transaction's recording, which would have the program too.
    let (cluster, mut accounts) = solana::show_accounts(Default::default());
    accounts.as_object_mut().unwrap().remove(&numbered(9));
    solana::show_accounts((cluster, accounts));
    assert!(!report(&value).contains("the amounts before it ran"));
}

/// A transaction the runtime refused, so it has no logs: `signers` of the
/// accounts sign, and Compute Budget gets these instructions.
fn refused(err: Value, signers: usize, accounts: &[(String, Value)], budget: &[Vec<u8>]) -> solana::Tx {
    show(accounts);
    let mut keys: Vec<&str> = accounts.iter().map(|(key, _)| key.as_str()).collect();
    keys.push("ComputeBudget111111111111111111111111111111");
    let program = keys.len() - 1;
    let instructions: Vec<Value> = budget
        .iter()
        .map(|data| json!({"programIdIndex": program, "accounts": [], "data": solana::bs58_encode(data)}))
        .collect();
    let value = json!({"result": {
        "meta": {"err": err, "logMessages": []},
        "transaction": {"message": {
            "header": {"numRequiredSignatures": signers, "numReadonlySignedAccounts": 0, "numReadonlyUnsignedAccounts": 1},
            "accountKeys": keys,
            "instructions": instructions,
        }},
    }});
    ai::analyze("t", "tests", &value)
}

#[test]
fn a_fee_the_payer_cannot_cover_is_worked_out() {
    let fee = |signers: usize, held: u64, budget: &[Vec<u8>]| {
        let accounts = [1, 2].map(|n| (numbered(n), held_account(solana::SYSTEM, held, &[])));
        shown(refused(json!("InsufficientFundsForFee"), signers, &accounts, budget))
    };
    let (copied, screen) = fee(2, 1000, &[]);
    let short = "the fee payer holds 0.000001000 SOL but the fee is 0.000010000 SOL, short by 0.000009000 SOL";
    assert!(copied.contains(&format!("- help: {short}\n")), "{copied}");
    assert!(screen.contains("DIAGNOSIS"), "{screen}");
    assert!(screen.contains(&format!("= help: {short} ")), "{screen}");

    let price = [&[3][..], &10_001u64.to_le_bytes()].concat();
    let limit = [&[2][..], &300_000u32.to_le_bytes()].concat();
    // 300 000 units at 10 001 millionths of a lamport is 3000.3, and rounds up.
    let (copied, _) = fee(1, 1000, &[limit, price.clone()]);
    assert!(
        copied.contains("the fee is 0.000008001 SOL, short by 0.000007001 SOL"),
        "{copied}"
    );

    let (copied, _) = fee(1, 1000, &[price]);
    assert!(
        copied.contains("- help: the fee payer holds 0.000001000 SOL, which does not cover the fee\n"),
        "{copied}"
    );
}

#[test]
fn a_rent_error_names_the_account_and_its_minimum() {
    let new = numbered(2);
    let accounts = [
        (numbered(1), held_account(solana::SYSTEM, 5_000_000, &[])),
        (new.clone(), Value::Null),
        (numbered(3), held_account(solana::TOKEN, 2_039_280, &[0; 165])),
    ];
    let rent = |index: usize| {
        let err = json!({"InsufficientFundsForRent": {"account_index": index}});
        shown(refused(err, 1, &accounts, &[]))
    };
    let (copied, screen) = rent(1);
    let told = format!(
        "account #1 ({}) held 0.000000000 SOL before, and must end with at least 0.000890880 SOL, the minimum for 0 bytes, or with nothing",
        crate::ui::widgets::short(&new)
    );
    assert!(copied.contains(&format!("- help: {told}\n")), "{copied}");
    assert!(copied.contains("error[runtime.InsufficientFundsForRent]"), "{copied}");
    assert!(screen.contains("DIAGNOSIS"), "{screen}");
    assert!(screen.contains("held 0.000000000 SOL before"), "{screen}");

    let (copied, _) = rent(0);
    assert!(
        copied.contains("- help: the fee payer held 0.005000000 SOL before"),
        "{copied}"
    );
    let (copied, _) = rent(2);
    assert!(
        copied.contains("at least 0.002039280 SOL, the minimum for 165 bytes"),
        "{copied}"
    );
}

#[test]
fn a_logged_owner_still_picks_out_the_account_that_has_it() {
    let logged = [
        format!("Left: {}", solana::TOKEN_2022),
        format!("Right: {}", solana::TOKEN),
    ];
    let mut value = rejected("redeem", &[1], [1, 2, 3], 0, &logged.each_ref().map(String::as_str));
    value["result"]["meta"]["err"] = json!({"InstructionError": [0, "IllegalOwner"]});
    let tx = ai::analyze("t", "tests", &value);
    let owners = tx
        .findings
        .iter()
        .filter(|f| f.kind == validate::FindingKind::WrongOwner);
    let blamed: Vec<&str> = owners.map(|finding| finding.role.as_str()).collect();
    assert_eq!(blamed, ["user_tokens"]);
}
