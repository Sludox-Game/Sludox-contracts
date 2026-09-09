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
    /// Payout was already claimed
    PayoutAlreadyClaimed = 20,
    /// Dispute window has not yet passed for emergency refund
    RefundTooEarly = 21,
    /// No escrowed balance available for refund
    NoRefundAvailable = 22,
    /// Invalid prize distribution percentages
    InvalidShares = 23,
    /// Tournament jackpot pool has insufficient balance
    TournamentPoolEmpty = 24,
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
    /// Payout claimed status for a match
    PayoutClaimed(Address),
    /// Accumulated tournament jackpot pool
    TournamentPool,
    /// Winner payout stored for claiming
    WinnerPayout(Address),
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
    /// Token contract address if multi-token escrow (USDC, EURC, XLM)
    pub token: Option<Address>,
    /// Ledger timestamp when match was initialized
    pub created_at: u64,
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

    /// Initialize a new match with multi-token escrow option (USDC, EURC, XLM) (SG-C01, SG-C06).
    pub fn initialize_match_multi_token(
        env: Env,
        match_id: Address,
        players: Vec<Address>,
        buy_in_amount: i128,
        token: Option<Address>,
    ) -> Result<(), ContractError> {
        // Ensure match doesn't already exist
        if env
            .storage()
            .instance()
            .has(&DataKey::Match(match_id.clone()))
        {
            return Err(ContractError::MatchAlreadyExists);
        }

        // Validate player count (supports 2-player and 4-player matches for SG-C07 benchmarks)
        if players.len() != 2 && players.len() != 4 {
            return Err(ContractError::InvalidAmount);
        }

        if buy_in_amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }

        // Transfer tokens from players to contract if token contract address provided (SG-C01)
        if let Some(ref token_addr) = token {
            let contract_address = env.current_contract_address();
            let client = soroban_sdk::token::Client::new(&env, token_addr);
            for player in players.iter() {
                client.transfer(&player, &contract_address, &buy_in_amount);
            }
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
        let created_at = env.ledger().timestamp();
        let match_state = MatchState {
            id: match_id.clone(),
            players: players.clone(),
            total_escrow,
            status: MatchStatus::Active,
            winner_index: -1i128,
            token: token.clone(),
            created_at,
        };

        env.storage()
            .instance()
            .set(&DataKey::Match(match_id.clone()), &match_state);

        // Emit MatchCreated event (SG-C06)
        env.events().publish(
            (soroban_sdk::symbol_short!("created"), match_id),
            (players, buy_in_amount, token),
        );

        Ok(())
    }

    /// Legacy / default match initialization with 4 players in stroops (SG-C01 backward compatibility)
    pub fn initialize_match(
        env: Env,
        match_id: Address,
        players: Vec<Address>,
        buy_in_amount: i128,
    ) -> Result<(), ContractError> {
        if players.len() != 4 {
            return Err(ContractError::InvalidAmount);
        }
        Self::initialize_match_multi_token(env, match_id, players, buy_in_amount, None)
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
            &DataKey::Balance(match_id.clone(), victim.clone()),
            &new_victim_balance,
        );

        // Add to capturer
        let capturer_balance = Self::get_player_balance(&env, &match_id, &capturer)?;
        let new_capturer_balance = capturer_balance + capture_reward;
        env.storage().instance().set(
            &DataKey::Balance(match_id.clone(), capturer.clone()),
            &new_capturer_balance,
        );

        // Emit Capture event (SG-C06)
        env.events().publish(
            (soroban_sdk::symbol_short!("capture"), match_id),
            (capturer, victim, capture_reward),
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

        // Calculate rake & winner payout
        let rake = match_state.total_escrow * rake_percent / 100;
        let winner_payout = match_state.total_escrow - rake;

        // Automated tournament prize pool collection (SG-C03): 25% of rake goes to tournament pool
        let tournament_rake = rake / 4;
        let platform_rake = rake - tournament_rake;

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
                .set(&DataKey::GameState(match_id.clone()), &gs);
        }

        // Store winner payout for anti-reentrancy claim (SG-C04)
        env.storage()
            .instance()
            .set(&DataKey::WinnerPayout(match_id.clone()), &winner_payout);

        // Accumulate platform rake
        let total_rake: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TotalRake)
            .unwrap_or(0);
        env.storage()
            .instance()
            .set(&DataKey::TotalRake, &(total_rake + platform_rake));

        // Accumulate tournament jackpot pool (SG-C03)
        let current_tournament: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TournamentPool)
            .unwrap_or(0);
        env.storage().instance().set(
            &DataKey::TournamentPool,
            &(current_tournament + tournament_rake),
        );

        // Emit MatchConcluded event (SG-C06)
        env.events().publish(
            (soroban_sdk::symbol_short!("concluded"), match_id),
            (winner, winner_payout, rake),
        );

        Ok(())
    }

    /// Claim payout with anti-reentrancy guard (SG-C04, SG-C06)
    pub fn claim_payout(
        env: Env,
        match_id: Address,
        claimant: Address,
    ) -> Result<i128, ContractError> {
        let match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Finished {
            return Err(ContractError::MatchAlreadyFinished);
        }

        let winner_idx = match_state.winner_index;
        if winner_idx < 0 {
            return Err(ContractError::PlayerNotInMatch);
        }
        let winner_addr = match_state
            .players
            .get(winner_idx as u32)
            .ok_or(ContractError::PlayerNotInMatch)?;

        if claimant != winner_addr {
            return Err(ContractError::Unauthorized);
        }

        // Anti-reentrancy check: ensure payout has not already been claimed
        if env
            .storage()
            .instance()
            .has(&DataKey::PayoutClaimed(match_id.clone()))
        {
            return Err(ContractError::PayoutAlreadyClaimed);
        }

        let payout: i128 = env
            .storage()
            .instance()
            .get(&DataKey::WinnerPayout(match_id.clone()))
            .unwrap_or(0);

        if payout <= 0 {
            return Err(ContractError::InsufficientBalance);
        }

        // Effect: mark claimed before interaction
        env.storage()
            .instance()
            .set(&DataKey::PayoutClaimed(match_id.clone()), &true);

        // Interaction: if token contract is present, transfer SAC tokens
        if let Some(ref token_addr) = match_state.token {
            let client = soroban_sdk::token::Client::new(&env, token_addr);
            client.transfer(&env.current_contract_address(), &claimant, &payout);
        }

        // Emit PrizeClaimed event (SG-C06)
        env.events().publish(
            (soroban_sdk::symbol_short!("claimed"), match_id),
            (claimant, payout),
        );

        Ok(payout)
    }

    /// Check whether a match payout has already been claimed
    pub fn is_payout_claimed(env: Env, match_id: Address) -> bool {
        env.storage()
            .instance()
            .has(&DataKey::PayoutClaimed(match_id))
    }

    /// Dispute resolution window and emergency refund mechanism for stuck games (SG-C05, SG-C06).
    /// After 24 hours (86,400 seconds), any player can reclaim their remaining balance.
    pub fn emergency_refund(
        env: Env,
        match_id: Address,
        player: Address,
    ) -> Result<i128, ContractError> {
        let mut match_state = Self::get_match_state(&env, &match_id)?;
        if match_state.status != MatchStatus::Active {
            return Err(ContractError::MatchAlreadyFinished);
        }

        Self::verify_player_in_match(&match_state, &player)?;

        let current_time = env.ledger().timestamp();
        if current_time < match_state.created_at + 86400 {
            return Err(ContractError::RefundTooEarly);
        }

        let balance = Self::get_player_balance(&env, &match_id, &player)?;
        if balance <= 0 {
            return Err(ContractError::NoRefundAvailable);
        }

        // Effect: set player balance to 0
        env.storage()
            .instance()
            .set(&DataKey::Balance(match_id.clone(), player.clone()), &0i128);

        match_state.total_escrow -= balance;
        if match_state.total_escrow <= 0 {
            match_state.status = MatchStatus::Cancelled;
        }
        env.storage()
            .instance()
            .set(&DataKey::Match(match_id.clone()), &match_state);

        // Interaction: transfer tokens back if token contract address was configured
        if let Some(ref token_addr) = match_state.token {
            let client = soroban_sdk::token::Client::new(&env, token_addr);
            client.transfer(&env.current_contract_address(), &player, &balance);
        }

        // Emit EmergencyRefund event (SG-C06)
        env.events().publish(
            (soroban_sdk::symbol_short!("refund"), match_id),
            (player, balance),
        );

        Ok(balance)
    }

    // ── Tournament Prize Pool (SG-C03) ──

    /// Deposit into the accumulated tournament jackpot pool
    pub fn deposit_tournament_jackpot(env: Env, amount: i128) -> Result<i128, ContractError> {
        if amount <= 0 {
            return Err(ContractError::InvalidAmount);
        }
        let current: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TournamentPool)
            .unwrap_or(0);
        let new_pool = current + amount;
        env.storage()
            .instance()
            .set(&DataKey::TournamentPool, &new_pool);
        Ok(new_pool)
    }

    /// Query accumulated tournament jackpot pool balance
    pub fn get_tournament_pool(env: Env) -> i128 {
        env.storage()
            .instance()
            .get(&DataKey::TournamentPool)
            .unwrap_or(0)
    }

    /// Distribute tournament prize pool to top leaderboard addresses proportionally
    pub fn distribute_tournament_prizes(
        env: Env,
        top_players: Vec<Address>,
        percentages_bps: Vec<u32>,
    ) -> Result<(), ContractError> {
        if top_players.is_empty() || top_players.len() != percentages_bps.len() {
            return Err(ContractError::InvalidShares);
        }

        let pool: i128 = env
            .storage()
            .instance()
            .get(&DataKey::TournamentPool)
            .unwrap_or(0);
        if pool <= 0 {
            return Err(ContractError::TournamentPoolEmpty);
        }

        let mut sum_bps: u32 = 0;
        for bps in percentages_bps.iter() {
            sum_bps += bps;
        }
        if sum_bps != 10_000 {
            return Err(ContractError::InvalidShares);
        }

        for i in 0..top_players.len() {
            let player = top_players.get(i).unwrap();
            let bps = percentages_bps.get(i).unwrap();
            let prize = (pool * (bps as i128)) / 10_000;

            env.events().publish(
                (soroban_sdk::symbol_short!("tourney"), player.clone()),
                (prize, i + 1),
            );
        }

        env.storage()
            .instance()
            .set(&DataKey::TournamentPool, &0i128);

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
