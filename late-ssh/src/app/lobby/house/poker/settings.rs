/// The most a player can lose at poker in one UTC day, net of what they won,
/// summed over their `poker_bet` and `poker_payout` ledger rows. It bounds how
/// many chips one account can pass to another across the table.
pub const POKER_DAILY_LOSS_LIMIT: i64 = 10_000;

/// The largest stack a player can put at risk without being able to end the
/// day more than [`POKER_DAILY_LOSS_LIMIT`] down. `net_today` is positive for
/// a player who is up, so winnings raise it.
pub fn poker_stack_allowance(net_today: i64) -> i64 {
    (POKER_DAILY_LOSS_LIMIT + net_today).max(0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PokerPace {
    Quick,
    #[default]
    Standard,
    Chill,
}

impl PokerPace {
    pub fn action_timeout_secs(self) -> u64 {
        match self {
            Self::Quick => 20,
            Self::Standard => 45,
            Self::Chill => 90,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PokerTableSettings {
    pub pace: PokerPace,
    pub small_blind: i64,
    pub starting_stack: i64,
}

impl PokerTableSettings {
    pub fn small_blind(&self) -> i64 {
        self.small_blind
    }

    pub fn big_blind(&self) -> i64 {
        self.small_blind() * 2
    }

    pub fn starting_stack(&self) -> i64 {
        self.starting_stack
    }

    pub fn action_timeout_secs(&self) -> u64 {
        self.pace.action_timeout_secs()
    }
}

impl Default for PokerTableSettings {
    fn default() -> Self {
        Self {
            pace: PokerPace::Standard,
            small_blind: 10,
            starting_stack: 1_000,
        }
    }
}
