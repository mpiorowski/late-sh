use anyhow::Result;
use chrono::NaiveDate;
use tokio_postgres::Client;
use uuid::Uuid;

crate::user_scoped_model! {
    table = "spider_games";
    user_field = user_id;
    params = GameParams;
    struct Game {
        @data
        pub user_id: Uuid,
        pub mode: String,
        pub difficulty_key: String,
        pub puzzle_date: Option<NaiveDate>,
        pub puzzle_seed: i64,
        pub stock: serde_json::Value,
        pub foundations: serde_json::Value,
        pub tableau: serde_json::Value,
        pub is_game_over: bool,
        pub score: i32,
    }
}

crate::user_scoped_model! {
    table = "spider_daily_wins";
    user_field = user_id;
    params = DailyWinParams;
    struct DailyWin {
        @data
        pub user_id: Uuid,
        pub difficulty_key: String,
        pub puzzle_date: NaiveDate,
        pub score: i32,
    }
}

impl Game {
    pub async fn upsert(client: &Client, params: GameParams) -> Result<Self> {
        let row = client
            .query_one(
                "INSERT INTO spider_games (user_id, mode, difficulty_key, puzzle_date, puzzle_seed, stock, foundations, tableau, is_game_over, score)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                 ON CONFLICT (user_id, difficulty_key, mode) DO UPDATE SET puzzle_date = $4, puzzle_seed = $5, stock = $6, foundations = $7, tableau = $8, is_game_over = $9, score = $10, updated = current_timestamp
                 RETURNING *",
                &[
                    &params.user_id,
                    &params.mode,
                    &params.difficulty_key,
                    &params.puzzle_date,
                    &params.puzzle_seed,
                    &params.stock,
                    &params.foundations,
                    &params.tableau,
                    &params.is_game_over,
                    &params.score,
                ],
            )
            .await?;
        Ok(Self::from(row))
    }
}

/// A recorded daily win and whether this call inserted it. As Solitaire's:
/// a deal won again (the last run undone and re-collected) only keeps the
/// best score, and `fresh` is false so nothing downstream counts it twice.
#[derive(Debug)]
pub struct WinRecord {
    pub win: DailyWin,
    pub fresh: bool,
}

impl DailyWin {
    pub async fn record_win(
        client: &Client,
        user_id: Uuid,
        difficulty_key: String,
        puzzle_date: NaiveDate,
        score: i32,
    ) -> Result<WinRecord> {
        let row = client
            .query_one(
                &format!(
                    "WITH win AS (
                         INSERT INTO spider_daily_wins (user_id, difficulty_key, puzzle_date, score)
                         VALUES ($1, $2, $3, $4)
                         ON CONFLICT (user_id, difficulty_key, puzzle_date) DO UPDATE SET score = GREATEST(spider_daily_wins.score, $4), updated = current_timestamp
                         RETURNING *, (xmax = 0) AS fresh_win
                     ),
                     total AS (
                         {bump}
                     )
                     SELECT * FROM win",
                    bump = super::leaderboard::bump_daily_win_total_sql(
                        super::leaderboard::DailyPuzzle::Spider
                    ),
                ),
                &[&user_id, &difficulty_key, &puzzle_date, &score],
            )
            .await?;
        let fresh = row.get("fresh_win");
        Ok(WinRecord {
            win: Self::from(row),
            fresh,
        })
    }

    pub async fn has_won_today(
        client: &Client,
        user_id: Uuid,
        difficulty_key: &str,
        puzzle_date: NaiveDate,
    ) -> Result<bool> {
        let row = client
            .query_opt(
                "SELECT id FROM spider_daily_wins WHERE user_id = $1 AND difficulty_key = $2 AND puzzle_date = $3",
                &[&user_id, &difficulty_key, &puzzle_date],
            )
            .await?;
        Ok(row.is_some())
    }
}
