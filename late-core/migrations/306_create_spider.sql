-- Spider Solitaire: the Arcade's second card daily, two boards a day.
-- Shaped on `012_create_solitaire.sql`, minus the waste pile Spider has no
-- use for: its stock deals a row across the tableau instead of turning
-- cards over one at a time.
CREATE TABLE spider_games (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    updated TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    mode VARCHAR NOT NULL,
    difficulty_key VARCHAR NOT NULL,
    puzzle_date DATE,
    puzzle_seed BIGINT NOT NULL,
    stock JSONB NOT NULL,
    foundations JSONB NOT NULL,
    tableau JSONB NOT NULL,
    is_game_over BOOLEAN NOT NULL DEFAULT false,
    score INT NOT NULL DEFAULT 0,
    UNIQUE(user_id, difficulty_key, mode)
);

CREATE TABLE spider_daily_wins (
    id UUID PRIMARY KEY DEFAULT uuidv7(),
    created TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    updated TIMESTAMPTZ NOT NULL DEFAULT current_timestamp,
    user_id UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    difficulty_key VARCHAR NOT NULL,
    puzzle_date DATE NOT NULL,
    score INT NOT NULL DEFAULT 0,
    UNIQUE(user_id, difficulty_key, puzzle_date)
);

-- The daily-win payouts, one per board of `DailyPuzzle::Spider::tiers()` at
-- that tier's `Difficulty::chips`: 2-suit medium (250), 4-suit hard (500).
-- The keys are what `reward::daily_puzzle_reward_key` builds.
INSERT INTO reward_templates
    (key, title, description, cadence, bucket, domain, difficulty, kind, params, target, reward_chips, weight, is_quest, claim_policy, cooldown_seconds)
VALUES
    ('spider_daily_2_suit_win', 'Win 2-suit Spider', 'Finish today''s 2-suit Spider deal.', NULL, NULL, 'puzzle', 'medium', 'daily_puzzle_win', '{"game":"spider","difficulty":"2-suit","payout_kind":"daily_win_2_suit"}'::jsonb, 1, 250, 100, false, 'utc_day', NULL),
    ('spider_daily_4_suit_win', 'Win 4-suit Spider', 'Finish today''s 4-suit Spider deal.', NULL, NULL, 'puzzle', 'hard', 'daily_puzzle_win', '{"game":"spider","difficulty":"4-suit","payout_kind":"daily_win_4_suit"}'::jsonb, 1, 500, 100, false, 'utc_day', NULL),
-- The quest pool: the medium board as a daily quest, the hard one as a
-- weekly, following the keyed games seeded in `271_seed_new_arcade_quests.sql`.
    ('win_2_suit_spider', 'Win 2-suit Spider', 'Finish today''s 2-suit Spider deal.', 'daily', 'skill', 'puzzle', 'medium', 'daily_puzzle_win', '{"game":"spider","difficulty":"2-suit"}'::jsonb, 1, 375, 100, true, 'assignment', NULL),
    ('win_4_suit_spider', 'Win 4-suit Spider', 'Finish a 4-suit Spider deal any day this week.', 'weekly', 'skill', 'puzzle', 'hard', 'daily_puzzle_win', '{"game":"spider","difficulty":"4-suit"}'::jsonb, 1, 750, 100, true, 'assignment', NULL)
ON CONFLICT (key) DO UPDATE SET
    title = EXCLUDED.title,
    description = EXCLUDED.description,
    cadence = EXCLUDED.cadence,
    bucket = EXCLUDED.bucket,
    domain = EXCLUDED.domain,
    difficulty = EXCLUDED.difficulty,
    kind = EXCLUDED.kind,
    params = EXCLUDED.params,
    target = EXCLUDED.target,
    reward_chips = EXCLUDED.reward_chips,
    weight = EXCLUDED.weight,
    is_quest = EXCLUDED.is_quest,
    claim_policy = EXCLUDED.claim_policy,
    cooldown_seconds = EXCLUDED.cooldown_seconds,
    active = true,
    updated = current_timestamp;
