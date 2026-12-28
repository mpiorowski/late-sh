#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlackjackPace {
    Quick,
    #[default]
    Standard,
    Chill,
}

impl BlackjackPace {
    pub fn action_timeout_secs(self) -> u64 {
        match self {
            Self::Quick => 2 * 60,
            Self::Standard => 5 * 60,
            Self::Chill => 10 * 60,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlackjackTableSettings {
    pub pace: BlackjackPace,
    pub stake: i64,
}

impl BlackjackTableSettings {
    pub fn min_bet(&self) -> i64 {
        self.stake
    }

    pub fn max_bet(&self) -> i64 {
        self.min_bet() * 10
    }

    pub fn chip_denominations(&self) -> Vec<i64> {
        let stake = self.min_bet();
        vec![stake, stake * 2, stake * 5, stake * 10]
    }

    pub fn action_timeout_secs(&self) -> u64 {
        self.pace.action_timeout_secs()
    }
}

impl Default for BlackjackTableSettings {
    fn default() -> Self {
        Self {
            pace: BlackjackPace::Standard,
            stake: 10,
        }
    }
}
