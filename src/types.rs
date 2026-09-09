// ──────────────────────────────────────────────
// Sludox Contract Shared Types
// ──────────────────────────────────────────────

use soroban_sdk::{contracttype, Address, Bytes, Map, Vec};

/// Player colors for the Ludo board
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlayerColor {
    Red,
    Blue,
    Green,
    Yellow,
}

/// Token position on the board
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TokenPosition {
    pub token_id: u32,
    pub position: i32, // -1 = home, 0-51 = board, 52+ = finish path
    pub is_finished: bool,
}

/// Player state within a match
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerState {
    pub wallet: Address,
    pub color: PlayerColor,
    pub tokens: Vec<TokenPosition>,
    pub is_ai: bool,
}

/// Match configuration parameters
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchConfig {
    pub buy_in_amount: i128,  // In stroops
    pub capture_reward: i128, // In stroops
    pub turn_timeout_seconds: u32,
    pub max_timeout_strikes: u32,
    pub token: Option<Address>,
}

/// Rebate pool entry
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RebateEntry {
    pub player: Address,
    pub tickets: u32,
    pub match_id: Address,
}

// ─── Dice & Move Types ───────────────────────

/// Commitment to a future dice roll reveal.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiceCommitment {
    pub player: Address,
    pub commit_hash: Bytes, // SHA-256 hash (32 bytes)
    pub match_id: Address,
}

/// A dice roll reveal containing the original nonce and value.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiceReveal {
    pub player: Address,
    pub nonce: u64,
    pub value: u32,
    pub match_id: Address,
}

/// Describes a token movement on the board.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MoveAction {
    pub token_id: u32,
    pub from_position: i32,
    pub to_position: i32,
}

/// Full on-chain game state for a Ludo match.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GameState {
    pub match_id: Address,
    pub current_turn_index: u32,
    pub players: Vec<Address>,
    pub turn_order: Vec<Address>,
    pub turn_deadline: u64,
    pub timeout_strikes: Map<Address, u32>,
    pub ai_controlled: Map<Address, bool>,
    pub finished: bool,
}

/// Whitelist entry for AI move validation.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AIMoveWhitelist {
    pub from_position: i32,
    pub to_position: i32,
    pub token_id: u32,
}
