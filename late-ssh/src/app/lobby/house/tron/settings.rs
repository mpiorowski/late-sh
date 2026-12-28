#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TronSpeed {
    Chill,
    #[default]
    Standard,
    Quick,
}

impl TronSpeed {
    pub fn label(self) -> &'static str {
        match self {
            Self::Chill => "chill",
            Self::Standard => "standard",
            Self::Quick => "quick",
        }
    }

    pub fn tick_millis(self) -> u64 {
        match self {
            Self::Chill => 700,
            Self::Standard => 450,
            Self::Quick => 275,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TronMode {
    Classic,
    Gaps,
    #[default]
    Glitch,
}

impl TronMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Gaps => "gaps",
            Self::Glitch => "glitch",
        }
    }

    pub fn has_gaps(self) -> bool {
        matches!(self, Self::Gaps | Self::Glitch)
    }

    pub fn has_pickups(self) -> bool {
        matches!(self, Self::Glitch)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TronTableSettings {
    pub speed: TronSpeed,
    pub mode: TronMode,
}

impl Default for TronTableSettings {
    fn default() -> Self {
        Self {
            speed: TronSpeed::Standard,
            mode: TronMode::Glitch,
        }
    }
}

impl TronTableSettings {
    pub fn label(self) -> String {
        format!("{} · {}", self.speed.label(), self.mode.label())
    }
}
