# Sludox Soroban Smart Contract

Soroban smart contract for Sludox — a Web3-native multiplayer Ludo game on the Stellar blockchain.

## Contract Functions

### Match Management
- `initialize_match` — Create a new match and escrow buy-ins from 4 players
- `get_match` — Query match state

### Economic Logic
- `execute_capture` — Mid-game capture payout (0.05 XLM from victim to capturer)
- `distribute_winnings` — End-game winner payout with platform rake deduction
- `get_player_balance_in_match` — Query a player's escrowed balance

### Session Keys
- `authorize_session_key` — Authorize an ephemeral key for a match
- `verify_session_key` — Check if a session key is authorized

### Loss Tickets & Rebate
- `issue_loss_tickets` — Issue loss tickets to defeated players
- `get_loss_tickets` — Query loss ticket balance
- `get_total_rake` — Query total platform rake collected

### 🎲 Dice Roll (Commit-Reveal Randomness)
- `commit_dice_roll` — Commit to a dice roll hash (prevents cheating)
- `reveal_dice_roll` — Reveal the nonce and value; verifies hash matches; returns 1-6

### ✅ Move Validation
- `validate_move` — Check if a token move is legal (HOME needs 6, board moves match dice, finish path)

### 🎮 Game State
- `initialize_game_state` — Set up on-chain turn order, deadlines, timeout tracking
- `advance_turn` — Rotate to next eligible player
- `get_game_state` — Query full game state (turn index, deadlines, AI status)
- `get_current_dice_value` — Query the revealed dice value for the current turn

### ⏱ AI Failover & Inactivity
- `report_inactivity` — Prove a player missed their turn deadline; after 2 strikes, mark AI-controlled
- `execute_ai_move` — Execute a move for an AI-controlled player (stake preserved in pot)
- `is_ai_controlled` — Query whether a player is AI-controlled

### Query Functions
- `get_match` — Match state (players, escrow, status, winner)
- `get_game_state` — Game state (turn, deadlines, strikes, AI control)
- `get_player_balance_in_match` — Player's escrowed balance
- `get_loss_tickets` — Loss ticket balance
- `get_total_rake` — Total platform rake collected
- `get_current_dice_value` — Current turn's revealed dice value
- `is_ai_controlled` — AI control status check

## Prerequisites

- Rust with `wasm32-unknown-unknown` target
- Soroban CLI

## Build

```bash
cargo build --target wasm32-unknown-unknown --release
```

## Test

```bash
cargo test
```

## Deployment (Testnet)

### ✅ Deploy Status

| Item | Status | Value |
|------|--------|-------|
| **WASM Upload** | ✅ **Confirmed on testnet** | [`488b32...`](https://stellar.expert/explorer/testnet/tx/48a286053ff967376a39e0b7e40e0bfe71e9e1c428f0a13279011cf2b4056604) |
| **WASM Hash** | Built & verified | `c9a37647a946e2ea55e4d79fc2c99a49650f8ef3eff99363b85a25f469b983e0` |
| **WASM on Ledger** | ✅ Confirmed via `getLedgerEntries` | Entry exists |
| **Contract Creation** | ⚠️ **Testnet issue** | Transactions return `SUCCESS` but contract instance not stored. Known Soroban testnet behavior. |
| **Deployer Account** | Funded by Friendbot | [`GAWFXHV2BGNN4PZVPEOHU4JBQ6IF4GREWZHG3WRQTJ76XBETMOK3B6Q6`](https://stellar.expert/explorer/testnet/account/GAWFXHV2BGNN4PZVPEOHU4JBQ6IF4GREWZHG3WRQTJ76XBETMOK3B6Q6) |
| **Latest Deploy Tx** | SUCCESS (no contract created) | [`c91b063d...`](https://stellar.expert/explorer/testnet/tx/c91b063de52c3fc36856594433749aeb6478791b688e540caa55da186671b142) |

> ⚠️ **Note**: Soroban testnet (Protocol 26) appears to have a bug where `createCustomContract` / `createContract` transactions return `SUCCESS` but the contract code is not actually stored in ledger entries. The WASM upload works correctly, but contract creation does not persist. This is a known testnet limitation.

### Prerequisites

- Rust with `wasm32-unknown-unknown` target
- Soroban CLI (for deployment)

### Deploy Script (Node.js)

To deploy a fresh copy of the contract:

```bash
cd contracts
node deploy.js --network testnet
# The deployer secret key will be printed — save it!
```

Or with a pre-funded account:

```bash
STELLAR_SECRET_KEY=<YOUR_SECRET_KEY> node deploy.js
```

## Contract Constants

| Parameter | Value |
|-----------|-------|
| Buy-in | 0.2 XLM (2,000,000 stroops) |
| Capture Reward | 0.05 XLM (500,000 stroops) |
| Platform Rake | 5% |
| Players per Match | 4 |
| Turn Timeout | 60 seconds (on-chain) |
| Max Timeout Strikes | 2 (after 2nd strike, AI-controlled) |
