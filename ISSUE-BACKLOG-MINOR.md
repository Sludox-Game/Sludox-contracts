# Sludox-contracts — Minor Issues Backlog (9 Issues)

Sized strictly as **100 pts (Trivial / Good First Issue)** in Drips Wave criteria.

---

## #1: Add docstrings explaining turn timeout penalty math and escrow rules in game_engine

- **Labels**: `complexity:trivial, contract, documentation, good first issue`

- **Complexity**: `100 pts` (Trivial)


### Summary
Add Rust docstrings and inline comments detailing turn clock expiration rules, forfeiture mechanisms, and pot disbursement in `game_engine/src/lib.rs`.

### Requirements
- Document turn timer constants (`TURN_LIMIT_LEDGERS = 100`).
- Explain forfeiture escrow payouts to remaining active players.
- Verify `cargo doc --no-deps` completes without warnings.

---

## #2: Add build status, Soroban version, and MIT license badges to README.md

- **Labels**: `complexity:trivial, contract, documentation`

- **Complexity**: `100 pts` (Trivial)


### Summary
Update smart contract repository `README.md` with official Shields.io badges.

### Requirements
- Add badges for CI workflow status, Soroban SDK v22, and MIT license.
- Ensure all badge URLs link to live repository files.
- Verify clean markdown formatting.

---

## #3: Add unit test verifying that non-players cannot execute moves in an active match

- **Labels**: `complexity:trivial, contract, testing, security`

- **Complexity**: `100 pts` (Trivial)


### Summary
Ensure the game contract enforces strict caller authorization so unauthorized addresses cannot tamper with board state.

### Requirements
- Write test in `tests/game_tests.rs` attempting to invoke `play_turn` from an address not registered in the game lobby.
- Assert call reverts with `Error::NotAPlayer`.
- Confirm full test suite passes with `cargo test`.

---

## #4: Add unit test validating dice roll value bounds strictly between 1 and 6

- **Labels**: `complexity:trivial, contract, testing, good first issue`

- **Complexity**: `100 pts` (Trivial)


### Summary
Validate that the deterministic dice roll algorithm rejects or never outputs values outside `1..=6`.

### Requirements
- Write unit test asserting random dice generation bounds across 1,000 simulated rolls.
- Verify zero values (`0`) or out-of-range values (`>6`) trigger contract revert or are mathematically impossible.
- Ensure deterministic test execution.

---

## #5: Extract board safe square indices and board dimension constants to constants.rs

- **Labels**: `complexity:trivial, contract, code-hygiene`

- **Complexity**: `100 pts` (Trivial)


### Summary
Extract magic board coordinate numbers into a dedicated, well-documented `constants.rs` module.

### Requirements
- Define `pub const BOARD_TRACK_LENGTH: u32 = 52;`, `pub const HOME_RUN_LENGTH: u32 = 6;`, `pub const SAFE_SQUARES: [u32; 8] = [1, 9, 14, 22, 27, 35, 40, 48];`.
- Replace hardcoded coordinate literals in `ludo_rules.rs`.
- Ensure all tests pass with code 0.

---

## #6: Add error code explanation comments and client-facing error names in errors.rs

- **Labels**: `complexity:trivial, contract, documentation, good first issue`

- **Complexity**: `100 pts` (Trivial)


### Summary
Document each enum variant in `errors.rs` to streamline WebSocket backend error propagation.

### Requirements
- Annotate `GameNotFound`, `LobbyFull`, `NotYourTurn`, `InvalidPieceMove`, and `GameAlreadyFinished`.
- Include recommended remediation tips in docstrings.
- Verify error codes match protocol specifications.

---

## #7: Add cargo fmt --check and cargo clippy --all-targets linting script

- **Labels**: `complexity:trivial, contract, ci, tooling`

- **Complexity**: `100 pts` (Trivial)


### Summary
Standardize code style and static analysis across all game contract crates.

### Requirements
- Add `lint` script in `scripts/check.sh` and Makefile target.
- Verify no clippy warnings on current code.
- Document in `CONTRIBUTING.md`.

---

## #8: Add gas consumption benchmark report for 2-player vs 4-player game initialization

- **Labels**: `complexity:trivial, contract, documentation`

- **Complexity**: `100 pts` (Trivial)


### Summary
Record CPU instructions and memory consumption comparing 2-player and 4-player game lobby setup and pot escrow.

### Requirements
- Run budget meter tests for 2-player and 4-player setups.
- Create `BENCHMARKS.md` detailing CPU and RAM metrics.
- Provide instructions for running benchmark tests locally.

---

## #9: Add contract state machine overview and function signature table to README.md

- **Labels**: `complexity:trivial, contract, documentation`

- **Complexity**: `100 pts` (Trivial)


### Summary
Provide clear architectural documentation of Ludo game lifecycle stages: `WaitingForPlayers` -> `InProgress` -> `Finished` -> `Settled`.

### Requirements
- Add ASCII or Mermaid state diagram in `README.md`.
- Tabulate public functions with arguments and return types.
- Ensure formatting renders cleanly on GitHub.

---
