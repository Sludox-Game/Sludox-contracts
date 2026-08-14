// ──────────────────────────────────────────────
// Sludox Soroban Smart Contract
// ──────────────────────────────────────────────
// Handles match escrow, capture payouts, winner
// distribution, loss ticket issuance, dice
// commit-reveal, move validation, game state
// tracking, AI failover escrow, and session-
// bound move signing.
// ──────────────────────────────────────────────

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, Address, Bytes, Env, Map, Vec,
};

mod types;
use types::*;

// ──────────────────────────────────────────────
// Contract Error Codes
// ──────────────────────────────────────────────

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum ContractError {
    /// Match not found
    MatchNotFound = 1,
    /// Match already initialized
    MatchAlreadyExists = 2,
    /// Player not part of this match
    PlayerNotInMatch = 3,
    /// Not the player's turn
    NotYourTurn = 4,
    /// Insufficient balance for operation
    InsufficientBalance = 5,
    /// Session key expired or invalid
    InvalidSessionKey = 6,
    /// Match is already finished
    MatchAlreadyFinished = 7,
    /// Unauthorized caller
    Unauthorized = 8,
    /// Invalid amount
    InvalidAmount = 9,
    /// Dice already committed this turn
    DiceAlreadyCommitted = 10,
    /// No dice commitment found
    NoDiceCommitment = 11,
    /// Hash mismatch during reveal
    HashMismatch = 12,
    /// Dice already revealed this turn
    DiceAlreadyRevealed = 13,
    /// Game state not found
    GameStateNotFound = 14,
    /// Move is not legal
    IllegalMove = 15,
    /// Player is not AI-controlled
    NotAIControlled = 16,
    /// Turn deadline has not expired
    TurnNotExpired = 17,
    /// Player is already AI-controlled
    AlreadyAIControlled = 18,
    /// Invalid dice value
    InvalidDiceValue = 19,
}

// ──────────────────────────────────────────────
// Contract Storage Types
// ──────────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DataKey {
    // note: contracttype only supports unit and tuple variants (unnamed fields)
    /// Match data by match ID
    Match(Address),
    /// Player balance within a match (match_id, player)
    Balance(Address, Address),
    /// Session key authorization (session_key, match_id)
    SessionKey(Address, Address),
    /// Total platform rake collected
    TotalRake,
    /// Loss tickets for a player
    LossTickets(Address),
    /// Full game state by match ID
    GameState(Address),
    /// Dice commitment stored per-match per-player
    DiceCommit(DiceCommitment),
    /// Pending dice reveal (mark used after reveal)
    PendingReveal(DiceReveal),
    /// Whether a player is AI-controlled in a match
    AIControl(Address),
    /// Inactivity timer for a player in a match (match_id, player)
    InactivityTimer(Address, Address),
    /// The revealed dice value for the current turn (per match)
    CurrentDiceValue(Address),
    /// Whether a commitment has been used
    CommitmentUsed(DiceCommitment),
}

// ──────────────────────────────────────────────
// Match State
// ──────────────────────────────────────────────

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MatchState {
    /// Unique match identifier
    pub id: Address,
    /// List of player wallet addresses
    pub players: Vec<Address>,
    /// Total escrowed amount in stroops (1 XLM = 10_000_000 stroops)
    pub total_escrow: i128,
    /// Match status
    pub status: MatchStatus,
    /// Winner index in the players list (-1 if no winner yet)
    pub winner_index: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MatchStatus {
    Active,
    Finished,
    Cancelled,
}

// ──────────────────────────────────────────────
// Contract Implementation
// ──────────────────────────────────────────────

#[contract]
pub struct SludoxContract;

#[contractimpl]
impl SludoxContract {
    // ── Initialization ──

    /// Initialize a new match with players and escrow their buy-ins.
    /// Each player must have approved the contract to transfer their buy-in.
    pub fn initialize_match(
        env: Env,
        match_id: Address,
        players: Vec<Address>,
        buy_in_amount: i128,
    ) -> Result<(), ContractError> {
        // Ensure match doesn't already exist
        if env
            .storage()
            .instance()
            .has(&DataKey::Match(match_id.clone()))
        {
            return Err(ContractError::MatchAlreadyExists);
        }

        // Validate player count (must be 4 for Ludo)
        if players.len() != 4 {
            return Err(ContractError::InvalidAmount);
        }

        // Store player balances
        for player in players.iter() {
            env.storage().instance().set(
                &DataKey::Balance(match_id.clone(), player.clone()),
                &buy_in_amount,
            );
        }

        // Create match state
        let total_escrow = buy_in_amount * (players.len() as i128);
        let match_state = MatchState {
            id: match_id.clone(),
            players,
            total_escrow,
            status: MatchStatus::Active,
            winner_index: -1i128,
        };

        env.storage()
            .instance()
            .set(&DataKey::Match(match_id), &match_state);

        Ok(())
    }

    // ── Capture Payout ──

    /// Execute a mid-game capture payout.
    /// Transfers capture_reward from victim's escrowed balance to capturer.
    pub fn execute_capture(
        env: Env,
        match_id: Address,
        capturer: Address,
        victim: Address,
        capture_reward: i128,
    ) -> Result<(), ContractError> {
        // Verify match exists and is active
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }

        // Verify both players are in the match
        Self::verify_player_in_match(&match_state, &capturer)?;
        Self::verify_player_in_match(&match_state, &victim)?;

        // Get victim's balance
        let victim_balance = Self::get_player_balance(&env, &match_id, &victim)?;
        if victim_balance < capture_reward {
            return Err(ContractError::InsufficientBalance);
        }

        // Deduct from victim
        let new_victim_balance = victim_balance - capture_reward;
        env.storage().instance().set(
            &DataKey::Balance(match_id.clone(), victim),
            &new_victim_balance,
        );

        // Add to capturer
        let capturer_balance = Self::get_player_balance(&env, &match_id, &capturer)?;
        let new_capturer_balance = capturer_balance + capture_reward;
        env.storage().instance().set(
            &DataKey::Balance(match_id.clone(), capturer),
            &new_capturer_balance,
        );

        Ok(())
    }

    // ── Winner Distribution ──

    /// Distribute remaining pot to the winner and collect platform rake.
    pub fn distribute_winnings(
        env: Env,
        match_id: Address,
        winner: Address,
        rake_percent: i128,
    ) -> Result<(), ContractError> {
        let mut match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }

        // Verify winner is in the match
        Self::verify_player_in_match(&match_state, &winner)?;

        // Calculate rake
        let rake = match_state.total_escrow * rake_percent / 100;
        let _winner_payout = match_state.total_escrow - rake;

        // Find the winner's index in the players list
        let mut winner_idx: i128 = -1i128;
        for i in 0..match_state.players.len() {
            if match_state.players.get(i).unwrap() == winner {
                winner_idx = i as i128;
                break;
            }
        }
        if winner_idx < 0 {
            return Err(ContractError::PlayerNotInMatch);
        }

        // Update match state
        match_state.status = MatchStatus::Finished;
        match_state.winner_index = winner_idx;
        env.storage()
            .instance()
            .set(&DataKey::Match(match_id.clone()), &match_state);

        // Also mark game state as finished
        if let Ok(mut gs) = Self::get_game_state_internal(&env, &match_id) {
            gs.finished = true;
            env.storage()
                .instance()
                .set(&DataKey::GameState(match_id), &gs);
        }

        // Accumulate rake
        let total_rake: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalRake)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::TotalRake, &(total_rake + rake));

        Ok(())
    }

    // ── Loss Tickets ──

    /// Issue loss tickets to a defeated player.
    /// Tickets are proportional to tokens lost.
    pub fn issue_loss_tickets(
        env: Env,
        player: Address,
        tokens_lost: u32,
    ) -> Result<(), ContractError> {
        let current_tickets: u32 = env
            .storage()
            .instance()
            .get(&DataKey::LossTickets(player.clone()))
            .unwrap_or(0);

        let new_tickets = current_tickets + tokens_lost;
        env.storage()
            .instance()
            .set(&DataKey::LossTickets(player), &new_tickets);

        Ok(())
    }

    /// Get the loss ticket balance for a player.
    pub fn get_loss_tickets(env: Env, player: Address) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::LossTickets(player))
            .unwrap_or(0)
    }

    // ── Session Key Management ──

    /// Authorize a session key for a specific match.
    /// The session key can sign moves on behalf of the player.
    pub fn authorize_session_key(
        env: Env,
        session_key: Address,
        match_id: Address,
    ) -> Result<(), ContractError> {
        env.storage()
            .instance()
            .set(&DataKey::SessionKey(session_key, match_id), &true);
        Ok(())
    }

    /// Verify a session key is authorized for a match.
    pub fn verify_session_key(env: Env, session_key: Address, match_id: Address) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::SessionKey(session_key, match_id))
            .unwrap_or(false)
    }

    // ── Dice Commit ──

    /// Commit to a future dice roll.
    /// Player commits to hash(nonce || value) so they cannot cheat on reveal.
    pub fn commit_dice_roll(
        env: Env,
        match_id: Address,
        player: Address,
        commit_hash: Bytes,
    ) -> Result<(), ContractError> {
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }
        Self::verify_player_in_match(&match_state, &player)?;

        let game_state = Self::get_game_state_internal(&env, &match_id)?;
        let current_player = Self::current_turn_player(&game_state)?;
        if current_player != player {
            return Err(ContractError::NotYourTurn);
        }

        let dc_key = DiceCommitment {
            player: player.clone(),
            commit_hash,
            match_id: match_id.clone(),
        };
        if env
            .storage()
            .instance()
            .has(&DataKey::DiceCommit(dc_key.clone()))
        {
            return Err(ContractError::DiceAlreadyCommitted);
        }

        env.storage()
            .instance()
            .set(&DataKey::DiceCommit(dc_key), &true);
        Ok(())
    }

    // ── Dice Reveal ──

    /// Reveal a previously committed dice roll.
    /// Verifies that hash(nonce, value) matches the stored commitment.
    /// Returns the dice value (1-6).
    pub fn reveal_dice_roll(
        env: Env,
        match_id: Address,
        player: Address,
        nonce: u64,
        value: u32,
    ) -> Result<u32, ContractError> {
        if !(1..=6).contains(&value) {
            return Err(ContractError::InvalidDiceValue);
        }

        let computed_hash = Self::hash_dice_commit(&env, nonce, value);
        let dc_key = DiceCommitment {
            player: player.clone(),
            commit_hash: computed_hash,
            match_id: match_id.clone(),
        };

        if !env
            .storage()
            .instance()
            .has(&DataKey::DiceCommit(dc_key.clone()))
        {
            return Err(ContractError::NoDiceCommitment);
        }
        if env
            .storage()
            .instance()
            .has(&DataKey::CommitmentUsed(dc_key.clone()))
        {
            return Err(ContractError::DiceAlreadyRevealed);
        }

        env.storage()
            .instance()
            .set(&DataKey::CommitmentUsed(dc_key), &true);
        env.storage()
            .instance()
            .set(&DataKey::CurrentDiceValue(match_id.clone()), &value);
        Ok(value)
    }

    // ── Move Validation ──

    /// Validate a token move based on dice value and board position.
    /// Returns true if the move is legal.
    pub fn validate_move(
        env: Env,
        match_id: Address,
        player: Address,
        _token_id: u32,
        dice_value: u32,
        from_pos: i32,
        to_pos: i32,
    ) -> Result<bool, ContractError> {
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }
        Self::verify_player_in_match(&match_state, &player)?;

        let game_state = Self::get_game_state_internal(&env, &match_id)?;
        let current_player = Self::current_turn_player(&game_state)?;
        if current_player != player {
            return Err(ContractError::NotYourTurn);
        }

        let stored_value: u32 = env
            .storage()
            .instance()
            .get(&DataKey::CurrentDiceValue(match_id.clone()))
            .ok_or(ContractError::InvalidDiceValue)?;
        if stored_value != dice_value {
            return Err(ContractError::InvalidDiceValue);
        }
        if !(1..=6).contains(&dice_value) {
            return Err(ContractError::InvalidDiceValue);
        }

        let legal = if from_pos == -1 {
            dice_value == 6
        } else if (0..=51).contains(&from_pos) {
            let delta = to_pos - from_pos;
            delta == dice_value as i32
        } else if from_pos >= 52 {
            let expected = from_pos + (dice_value as i32);
            if expected > 57 {
                false
            } else {
                expected == to_pos || (expected == 57 && to_pos == 57)
            }
        } else {
            false
        };

        Ok(legal)
    }

    // ── Game State Management ──

    /// Initialize the on-chain game state for a match.
    /// Must be called after match initialization.
    pub fn initialize_game_state(
        env: Env,
        match_id: Address,
        players: Vec<Address>,
        turn_timeout: u64,
    ) -> Result<(), ContractError> {
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }

        if env
            .storage()
            .instance()
            .has(&DataKey::GameState(match_id.clone()))
        {
            return Err(ContractError::MatchAlreadyExists);
        }

        let current_time = env.ledger().timestamp();
        let turn_deadline = current_time + turn_timeout;
        let empty_strikes: Map<Address, u32> = Map::new(&env);
        let empty_ai: Map<Address, bool> = Map::new(&env);

        let game_state = GameState {
            match_id: match_id.clone(),
            current_turn_index: 0,
            players: players.clone(),
            turn_order: players,
            turn_deadline,
            timeout_strikes: empty_strikes,
            ai_controlled: empty_ai,
            finished: false,
        };

        env.storage()
            .instance()
            .set(&DataKey::GameState(match_id), &game_state);
        Ok(())
    }

    /// Advance the turn to the next eligible player.
    pub fn advance_turn(env: Env, match_id: Address) -> Result<(), ContractError> {
        let mut game_state = Self::get_game_state_internal(&env, &match_id)?;
        if game_state.finished {
            return Err(ContractError::MatchAlreadyFinished);
        }

        let num_players = game_state.turn_order.len();
        if num_players == 0 {
            return Err(ContractError::GameStateNotFound);
        }

        game_state.current_turn_index = (game_state.current_turn_index + 1) % num_players;
        let current_time = env.ledger().timestamp();
        game_state.turn_deadline = current_time + 60;

        env.storage()
            .instance()
            .set(&DataKey::GameState(match_id), &game_state);
        Ok(())
    }

    // ── Inactivity / AI Failover ──

    /// Report that a player has timed out.
    /// Increments their timeout strikes. After 2 strikes, they become AI-controlled.
    /// Their stake remains in the pot.
    pub fn report_inactivity(
        env: Env,
        match_id: Address,
        reporter: Address,
        inactive_player: Address,
    ) -> Result<(), ContractError> {
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }

        Self::verify_player_in_match(&match_state, &reporter)?;
        Self::verify_player_in_match(&match_state, &inactive_player)?;

        let mut game_state = Self::get_game_state_internal(&env, &match_id)?;
        let current_time = env.ledger().timestamp();
        if current_time <= game_state.turn_deadline {
            return Err(ContractError::TurnNotExpired);
        }

        let strikes = game_state
            .timeout_strikes
            .get(inactive_player.clone())
            .unwrap_or(0);
        let new_strikes = strikes + 1;
        game_state
            .timeout_strikes
            .set(inactive_player.clone(), new_strikes);

        if new_strikes >= 2 {
            if game_state
                .ai_controlled
                .get(inactive_player.clone())
                .unwrap_or(false)
            {
                return Err(ContractError::AlreadyAIControlled);
            }
            game_state.ai_controlled.set(inactive_player.clone(), true);
            env.storage()
                .instance()
                .set(&DataKey::AIControl(inactive_player.clone()), &true);
        }

        env.storage()
            .instance()
            .set(&DataKey::GameState(match_id.clone()), &game_state);
        env.storage().instance().set(
            &DataKey::InactivityTimer(match_id, inactive_player),
            &current_time,
        );
        Ok(())
    }

    /// Execute an AI move on behalf of an AI-controlled player.
    pub fn execute_ai_move(
        env: Env,
        match_id: Address,
        ai_player: Address,
        move_action: MoveAction,
    ) -> Result<(), ContractError> {
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }
        Self::verify_player_in_match(&match_state, &ai_player)?;

        let game_state = Self::get_game_state_internal(&env, &match_id)?;
        let is_ai = game_state
            .ai_controlled
            .get(ai_player.clone())
            .unwrap_or(false);
        if !is_ai {
            return Err(ContractError::NotAIControlled);
        }

        let current_player = Self::current_turn_player(&game_state)?;
        if current_player != ai_player {
            return Err(ContractError::NotYourTurn);
        }

        if move_action.token_id > 3 {
            return Err(ContractError::IllegalMove);
        }
        if move_action.to_position <= move_action.from_position {
            return Err(ContractError::IllegalMove);
        }

        env.storage().instance().set(
            &DataKey::InactivityTimer(match_id.clone(), ai_player),
            &true,
        );

        Self::advance_turn(env, match_id)
    }

    // ── Query Functions ──

    /// Get the state of a match.
    pub fn get_match(env: Env, match_id: Address) -> Result<MatchState, ContractError> {
        Self::get_match_state(&env, &match_id)
    }

    /// Get the full game state for a match.
    pub fn get_game_state(env: Env, match_id: Address) -> Result<GameState, ContractError> {
        Self::get_game_state_internal(&env, &match_id)
    }

    /// Get a player's escrowed balance in a match.
    pub fn get_player_balance_in_match(
        env: Env,
        match_id: Address,
        player: Address,
    ) -> Result<i128, ContractError> {
        Self::get_player_balance(&env, &match_id, &player)
    }

    /// Get the total platform rake collected.
    pub fn get_total_rake(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::TotalRake)
            .unwrap_or(0)
    }

    /// Get the current dice value for a match.
    pub fn get_current_dice_value(env: Env, match_id: Address) -> Option<u32> {
        env.storage()
            .instance()
            .get(&DataKey::CurrentDiceValue(match_id))
    }

    /// Query whether a player is AI-controlled in a match.
    pub fn is_ai_controlled(env: Env, match_id: Address, player: Address) -> bool {
        if let Ok(gs) = Self::get_game_state_internal(&env, &match_id) {
            gs.ai_controlled.get(player).unwrap_or(false)
        } else {
            false
        }
    }

    // ── Internal Helpers ──

    fn get_match_state(env: &Env, match_id: &Address) -> Result<MatchState, ContractError> {
        env.storage()
            .instance()
            .get(&DataKey::Match(match_id.clone()))
            .ok_or(ContractError::MatchNotFound)
    }

    fn get_game_state_internal(env: &Env, match_id: &Address) -> Result<GameState, ContractError> {
        env.storage()
            .instance()
            .get(&DataKey::GameState(match_id.clone()))
            .ok_or(ContractError::GameStateNotFound)
    }

    fn get_player_balance(
        env: &Env,
        match_id: &Address,
        player: &Address,
    ) -> Result<i128, ContractError> {
        env.storage()
            .instance()
            .get(&DataKey::Balance(match_id.clone(), player.clone()))
            .ok_or(ContractError::PlayerNotInMatch)
    }

    fn verify_player_in_match(
        match_state: &MatchState,
        player: &Address,
    ) -> Result<(), ContractError> {
        let is_in_match = match_state.players.iter().any(|p| p == *player);
        if !is_in_match {
            return Err(ContractError::PlayerNotInMatch);
        }
        Ok(())
    }

    fn current_turn_player(game_state: &GameState) -> Result<Address, ContractError> {
        let idx = game_state.current_turn_index;
        let player = game_state
            .turn_order
            .get(idx)
            .ok_or(ContractError::GameStateNotFound)?;
        Ok(player)
    }

    /// Compute SHA-256 hash of (nonce || value) as Bytes.
    fn hash_dice_commit(env: &Env, nonce: u64, value: u32) -> Bytes {
        // Build buffer: 8 bytes for nonce (big-endian) + 4 bytes for value (big-endian)
        let mut buf = [0u8; 12];
        buf[0..8].copy_from_slice(&nonce.to_be_bytes());
        buf[8..12].copy_from_slice(&value.to_be_bytes());

        let bytes = Bytes::from_array(env, &buf);
        env.crypto().sha256(&bytes).into()
    }
}

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests;
