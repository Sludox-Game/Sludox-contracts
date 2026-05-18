// ──────────────────────────────────────────────
// Sludox Contract Tests
// ──────────────────────────────────────────────

#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    vec, Address, Bytes, Env,
};

/// Helper to create a match with game state for testing.
fn setup_match_with_state<'a>(env: &'a Env, contract_id: &'a Address) -> (SludoxContractClient<'a>, Address, Vec<Address>) {
    let client = SludoxContractClient::new(env, contract_id);

    let match_id = Address::generate(env);
    let player1 = Address::generate(env);
    let player2 = Address::generate(env);
    let player3 = Address::generate(env);
    let player4 = Address::generate(env);

    let players = vec![env, player1, player2, player3, player4];
    let buy_in: i128 = 2_000_000;

    client.initialize_match(&match_id, &players, &buy_in);
    client.initialize_game_state(&match_id, &players, &60);

    (client, match_id, players)
}

/// Test match initialization with 4 players.
#[test]
fn test_initialize_match() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let match_id = Address::generate(&env);
    let player1 = Address::generate(&env);
    let player2 = Address::generate(&env);
    let player3 = Address::generate(&env);
    let player4 = Address::generate(&env);

    let players = vec![&env, player1, player2, player3, player4];
    let buy_in: i128 = 2_000_000;

    let client = SludoxContractClient::new(&env, &contract_id);
    client.initialize_match(&match_id, &players, &buy_in);

    let match_state = client.get_match(&match_id);
    assert_eq!(match_state.status, MatchStatus::Active);
    assert_eq!(match_state.players.len(), 4);
    assert_eq!(match_state.total_escrow, 8_000_000);
}

/// Test duplicate match initialization should fail.
#[test]
fn test_duplicate_match_fails() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let match_id = Address::generate(&env);
    let players = vec![
        &env,
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
        Address::generate(&env),
    ];

    let client = SludoxContractClient::new(&env, &contract_id);
    client.initialize_match(&match_id, &players, &2_000_000);

    let result = client.try_initialize_match(&match_id, &players, &2_000_000);
    assert_eq!(result, Err(Ok(ContractError::MatchAlreadyExists)));
}

/// Test capture payout between two players.
#[test]
fn test_capture_payout() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let match_id = Address::generate(&env);
    let capturer = Address::generate(&env);
    let victim = Address::generate(&env);
    let player3 = Address::generate(&env);
    let player4 = Address::generate(&env);

    let players = vec![&env, capturer.clone(), victim.clone(), player3, player4];
    let buy_in: i128 = 2_000_000;
    let capture_reward: i128 = 500_000;

    let client = SludoxContractClient::new(&env, &contract_id);
    client.initialize_match(&match_id, &players, &buy_in);

    client.execute_capture(
        &match_id,
        &capturer,
        &victim,
        &capture_reward,
    );

    let capturer_balance = client.get_player_balance_in_match(&match_id, &capturer);
    let victim_balance = client.get_player_balance_in_match(&match_id, &victim);

    assert_eq!(capturer_balance, buy_in + capture_reward);
    assert_eq!(victim_balance, buy_in - capture_reward);
}

/// Test winner distribution.
#[test]
fn test_winner_distribution() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let match_id = Address::generate(&env);
    let winner = Address::generate(&env);
    let player2 = Address::generate(&env);
    let player3 = Address::generate(&env);
    let player4 = Address::generate(&env);

    let players = vec![&env, winner.clone(), player2, player3, player4];
    let buy_in: i128 = 2_000_000;

    let client = SludoxContractClient::new(&env, &contract_id);
    client.initialize_match(&match_id, &players, &buy_in);

    let rake_percent: i128 = 5;
    client.distribute_winnings(&match_id, &winner, &rake_percent);

    let match_state = client.get_match(&match_id);
    assert_eq!(match_state.status, MatchStatus::Finished);
    // Winner is at index 0 in the players list
    assert_eq!(match_state.winner_index, 0);
}

/// Test loss ticket issuance.
#[test]
fn test_loss_tickets() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let player = Address::generate(&env);
    let client = SludoxContractClient::new(&env, &contract_id);

    client.issue_loss_tickets(&player, &3);
    assert_eq!(client.get_loss_tickets(&player), 3);

    client.issue_loss_tickets(&player, &2);
    assert_eq!(client.get_loss_tickets(&player), 5);
}

/// Test session key authorization.
#[test]
fn test_session_key() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let session_key = Address::generate(&env);
    let match_id = Address::generate(&env);

    let client = SludoxContractClient::new(&env, &contract_id);

    assert!(!client.verify_session_key(&session_key, &match_id));
    client.authorize_session_key(&session_key, &match_id);
    assert!(client.verify_session_key(&session_key, &match_id));
}

/// Test invalid player count on initialization.
#[test]
fn test_invalid_player_count() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let match_id = Address::generate(&env);
    let players = vec![&env, Address::generate(&env), Address::generate(&env)];

    let client = SludoxContractClient::new(&env, &contract_id);
    let result = client.try_initialize_match(&match_id, &players, &2_000_000);
    assert_eq!(result, Err(Ok(ContractError::InvalidAmount)));
}

/// Test capture with insufficient balance.
#[test]
fn test_capture_insufficient_balance() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);

    let match_id = Address::generate(&env);
    let capturer = Address::generate(&env);
    let victim = Address::generate(&env);
    let player3 = Address::generate(&env);
    let player4 = Address::generate(&env);

    let players = vec![&env, capturer.clone(), victim.clone(), player3, player4];
    let buy_in: i128 = 1_000_000;
    let capture_reward: i128 = 2_000_000;

    let client = SludoxContractClient::new(&env, &contract_id);
    client.initialize_match(&match_id, &players, &buy_in);

    let result = client.try_execute_capture(
        &match_id,
        &capturer,
        &victim,
        &capture_reward,
    );
    assert_eq!(result, Err(Ok(ContractError::InsufficientBalance)));
}

// ─── Tests for Dice Commit / Reveal ──────────

#[test]
fn test_commit_dice_roll() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();
    let nonce: u64 = 123456;
    let value: u32 = 4;

    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();

    client.commit_dice_roll(&match_id, &player, &hash);
}


#[test]
fn test_commit_dice_wrong_player() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(1).unwrap();
    let hash = Bytes::from_array(&env, &[0u8; 32]);

    let result = client.try_commit_dice_roll(&match_id, &player, &hash);
    assert_eq!(result, Err(Ok(ContractError::NotYourTurn)));
}

#[test]
fn test_reveal_dice_roll() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();
    let nonce: u64 = 42;
    let value: u32 = 3;

    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();

    client.commit_dice_roll(&match_id, &player, &hash);
    let revealed = client.reveal_dice_roll(&match_id, &player, &nonce, &value);
    assert_eq!(revealed, 3);

    let stored = client.get_current_dice_value(&match_id);
    assert_eq!(stored, Some(3));
}

#[test]
fn test_reveal_dice_hash_mismatch() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();
    let nonce: u64 = 42;
    let value: u32 = 3;

    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();
    client.commit_dice_roll(&match_id, &player, &hash);

    let result = client.try_reveal_dice_roll(&match_id, &player, &nonce, &5);
    assert_eq!(result, Err(Ok(ContractError::NoDiceCommitment)));
}

#[test]
fn test_reveal_invalid_dice_value() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();

    let result = client.try_reveal_dice_roll(&match_id, &player, &1, &0);
    assert_eq!(result, Err(Ok(ContractError::InvalidDiceValue)));

    let result = client.try_reveal_dice_roll(&match_id, &player, &1, &7);
    assert_eq!(result, Err(Ok(ContractError::InvalidDiceValue)));
}

// ─── Tests for Move Validation ────────────────

#[test]
fn test_validate_move_from_home() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();

    let nonce: u64 = 1;
    let value: u32 = 6;
    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();
    client.commit_dice_roll(&match_id, &player, &hash);
    client.reveal_dice_roll(&match_id, &player, &nonce, &value);

    let legal = client.validate_move(&match_id, &player, &0, &6, &-1, &0);
    assert!(legal);

    // With dice=6, moving from position 10 to 15 is illegal (delta=5, not 6)
    let illegal = client.validate_move(&match_id, &player, &0, &6, &10, &15);
    assert!(!illegal);
}


#[test]
fn test_validate_move_on_board() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();

    let nonce: u64 = 2;
    let value: u32 = 4;
    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();
    client.commit_dice_roll(&match_id, &player, &hash);
    client.reveal_dice_roll(&match_id, &player, &nonce, &value);

    let legal = client.validate_move(&match_id, &player, &0, &4, &10, &14);
    assert!(legal);

    let illegal = client.validate_move(&match_id, &player, &0, &4, &10, &15);
    assert!(!illegal);
}

#[test]
fn test_validate_move_finish_path() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();

    let nonce: u64 = 3;
    let value: u32 = 3;
    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();
    client.commit_dice_roll(&match_id, &player, &hash);
    client.reveal_dice_roll(&match_id, &player, &nonce, &value);

    let legal = client.validate_move(&match_id, &player, &0, &3, &54, &57);
    assert!(legal);

    let illegal = client.validate_move(&match_id, &player, &0, &3, &55, &58);
    assert!(!illegal);
}

#[test]
fn test_validate_move_wrong_player() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();
    let wrong_player = players.get(1).unwrap();

    let nonce: u64 = 1;
    let value: u32 = 6;
    let mut buf = [0u8; 12];
    buf[0..8].copy_from_slice(&nonce.to_be_bytes());
    buf[8..12].copy_from_slice(&value.to_be_bytes());
    let bytes = Bytes::from_array(&env, &buf);
    let hash: Bytes = env.crypto().sha256(&bytes).into();
    client.commit_dice_roll(&match_id, &player, &hash);
    client.reveal_dice_roll(&match_id, &player, &nonce, &value);

    let result = client.try_validate_move(&match_id, &wrong_player, &0, &6, &-1, &0);
    assert_eq!(result, Err(Ok(ContractError::NotYourTurn)));
}

#[test]
fn test_validate_move_no_dice() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();

    let result = client.try_validate_move(&match_id, &player, &0, &6, &-1, &0);
    assert_eq!(result, Err(Ok(ContractError::InvalidDiceValue)));
}

// ─── Tests for Game State Management ──────────

#[test]
fn test_initialize_game_state() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, _players) = setup_match_with_state(&env, &contract_id);

    let gs = client.get_game_state(&match_id);
    assert!(!gs.finished);
    assert_eq!(gs.current_turn_index, 0);
    assert_eq!(gs.players.len(), 4);
    assert_eq!(gs.turn_order.len(), 4);
    assert!(gs.turn_deadline > 0);
}

#[test]
fn test_advance_turn() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, _players) = setup_match_with_state(&env, &contract_id);

    let gs_before = client.get_game_state(&match_id);
    assert_eq!(gs_before.current_turn_index, 0);

    client.advance_turn(&match_id);

    let gs_after = client.get_game_state(&match_id);
    assert_eq!(gs_after.current_turn_index, 1);
}


#[test]
fn test_advance_turn_wraparound() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, _players) = setup_match_with_state(&env, &contract_id);

    for _ in 0..4 {
        client.advance_turn(&match_id);
    }
    let gs = client.get_game_state(&match_id);
    assert_eq!(gs.current_turn_index, 0);
}

#[test]
fn test_turn_order() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let gs = client.get_game_state(&match_id);
    let first_player = players.get(0).unwrap();
    assert_eq!(gs.turn_order.get(0).unwrap(), first_player);
}

// ─── Tests for Inactivity / AI Failover ───────

#[test]
fn test_report_inactivity_timeout() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    env.ledger().set_timestamp(999999999);

    let reporter = players.get(1).unwrap();
    let inactive = players.get(0).unwrap();

    client.report_inactivity(&match_id, &reporter, &inactive);
}

#[test]
fn test_report_inactivity_before_deadline() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let reporter = players.get(1).unwrap();
    let inactive = players.get(0).unwrap();

    let result = client.try_report_inactivity(&match_id, &reporter, &inactive);
    assert_eq!(result, Err(Ok(ContractError::TurnNotExpired)));
}

#[test]
fn test_ai_failover_after_two_strikes() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let reporter = players.get(1).unwrap();
    let inactive = players.get(0).unwrap();

    env.ledger().set_timestamp(999999999);
    client.report_inactivity(&match_id, &reporter, &inactive);
    assert!(!client.is_ai_controlled(&match_id, &inactive));

    env.ledger().set_timestamp(999999999 + 100);
    client.report_inactivity(&match_id, &reporter, &inactive);
    assert!(client.is_ai_controlled(&match_id, &inactive));
}


#[test]
fn test_execute_ai_move() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let reporter = players.get(1).unwrap();
    let ai_player = players.get(0).unwrap();

    env.ledger().set_timestamp(999999999);
    client.report_inactivity(&match_id, &reporter, &ai_player);
    env.ledger().set_timestamp(999999999 + 100);
    client.report_inactivity(&match_id, &reporter, &ai_player);

    assert!(client.is_ai_controlled(&match_id, &ai_player));

    let move_action = MoveAction {
        token_id: 0,
        from_position: -1,
        to_position: 0,
    };
    client.execute_ai_move(&match_id, &ai_player, &move_action);

    let gs = client.get_game_state(&match_id);
    assert_eq!(gs.current_turn_index, 1);
}

#[test]
fn test_execute_ai_move_non_ai() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let player = players.get(0).unwrap();
    let move_action = MoveAction {
        token_id: 0,
        from_position: -1,
        to_position: 0,
    };

    let result = client.try_execute_ai_move(&match_id, &player, &move_action);
    assert_eq!(result, Err(Ok(ContractError::NotAIControlled)));
}

#[test]
fn test_execute_ai_move_illegal_token() {
    let env = Env::default();
    let contract_id = env.register_contract(None, SludoxContract);
    let (client, match_id, players) = setup_match_with_state(&env, &contract_id);

    let reporter = players.get(1).unwrap();
    let ai_player = players.get(0).unwrap();

    env.ledger().set_timestamp(999999999);
    client.report_inactivity(&match_id, &reporter, &ai_player);
    env.ledger().set_timestamp(999999999 + 100);
    client.report_inactivity(&match_id, &reporter, &ai_player);

    let move_action = MoveAction {
        token_id: 99,
        from_position: -1,
        to_position: 0,
    };
    let result = client.try_execute_ai_move(&match_id, &ai_player, &move_action);
    assert_eq!(result, Err(Ok(ContractError::IllegalMove)));
}


