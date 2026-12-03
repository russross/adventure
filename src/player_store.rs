//! Shared SQLite schema and transactions for saved wins.

use std::time::UNIX_EPOCH;
#[cfg(not(target_arch = "wasm32"))]
use std::{env, fs, path::PathBuf};

use crate::adventure::{CompletedGame, Ending, Game};
use crate::input::Difficulty;
use crate::recording::{GameplayInputs, InputChange};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

const SCHEMA: &str = include_str!("recordings.sql");

pub struct PlayerStore(Connection);

pub struct SavedGame {
    pub id: i64,
    pub snapshot: String,
    pub inputs: GameplayInputs,
}

impl PlayerStore {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open() -> Result<Self, String> {
        let directory = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
            .ok_or("cannot locate the Adventure player database: HOME is unset")?
            .join("adventure");
        fs::create_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        let path = directory.join("player.sqlite3");
        let connection =
            Connection::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        Self::initialize(connection).map_err(|error| format!("{}: {error}", path.display()))
    }

    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    pub(crate) fn from_image(image: Option<&[u8]>) -> Result<Self, String> {
        use rusqlite::MAIN_DB;
        use std::io::Read;

        let mut connection = Connection::open_in_memory().map_err(database_error)?;
        if let Some(image) = image {
            if image.len() < 100 || &image[..16] != b"SQLite format 3\0" || image[18..20] != [1, 1]
            {
                return Err("invalid player database image".into());
            }
            let padding = [0; 20];
            connection
                .deserialize_read_exact(
                    MAIN_DB,
                    image.chain(padding.as_slice()),
                    image.len() + padding.len(),
                    false,
                )
                .map_err(database_error)?;
            let result: String = connection
                .query_row("PRAGMA quick_check", [], |row| row.get(0))
                .map_err(database_error)?;
            if result != "ok"
                || connection
                    .pragma_query_value(None, "user_version", |r| r.get::<_, u32>(0))
                    .map_err(database_error)?
                    != 1
            {
                return Err("invalid or unsupported player database".into());
            }
        }
        Self::initialize(connection)
    }

    #[cfg(all(feature = "web", target_arch = "wasm32"))]
    pub(crate) fn image(&self) -> Result<Vec<u8>, String> {
        self.0
            .serialize(rusqlite::MAIN_DB)
            .map(|image| image.to_vec())
            .map_err(database_error)
    }

    fn initialize(mut connection: Connection) -> Result<Self, String> {
        connection
            .execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(database_error)?;
        // Take the writer lock before checking the version so two first
        // launches cannot both try to initialize the database.
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(database_error)?;
        let version: u32 = transaction
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(database_error)?;
        match version {
            0 => transaction.execute_batch(SCHEMA).map_err(database_error)?,
            1 => {}
            _ => return Err(format!("unsupported player database version {version}")),
        }
        transaction.commit().map_err(database_error)?;
        Ok(Self(connection))
    }

    // A win and its input rows become visible together, including after a
    // restart. Dropping the transaction rolls both back on any write error.
    pub fn save(&mut self, game: CompletedGame) -> Result<(), String> {
        let transaction = self.0.transaction().map_err(database_error)?;
        let game_number = match game.game {
            Game::One => 1,
            Game::Two => 2,
            Game::Three => 3,
        };
        let ending = match game.ending {
            Ending::Victory => "victory",
            Ending::Select => "select",
            Ending::Reset => "reset",
            Ending::Quit => "quit",
        };
        let started_at = game
            .started_at
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?;
        let started_at =
            i64::try_from(started_at.as_micros()).map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO recordings (game_number, left_difficulty, right_difficulty,
                    snapshot, frames, reads, ending, started_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    game_number,
                    game.left_difficulty == Difficulty::A,
                    game.right_difficulty == Difficulty::A,
                    game.snapshot,
                    sqlite_integer(game.inputs.frames)?,
                    sqlite_integer(game.inputs.reads)?,
                    ending,
                    started_at,
                ],
            )
            .map_err(database_error)?;
        let id = transaction.last_insert_rowid();
        {
            let mut insert = transaction
                .prepare("INSERT INTO recording_inputs VALUES (?1, ?2, ?3, ?4)")
                .map_err(database_error)?;
            for change in game.inputs.changes {
                insert
                    .execute(params![
                        id,
                        sqlite_integer(change.read)?,
                        change.control.to_string(),
                        change.value
                    ])
                    .map_err(database_error)?;
            }
        }
        transaction.commit().map_err(database_error)
    }

    // Random ordering stays in the app. Prefer every other recording over the
    // last one, while still repeating it if it is the only win available.
    pub fn random_demo(&self, previous: Option<i64>) -> Result<Option<SavedGame>, String> {
        let selected = self
            .0
            .query_row(
                "SELECT id, snapshot, frames, reads FROM recordings
             ORDER BY id = ?1, random() LIMIT 1",
                [previous],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
            .map_err(database_error)?;
        let Some((id, snapshot, frames, reads)) = selected else {
            return Ok(None);
        };
        let mut select = self
            .0
            .prepare(
                "SELECT read_number, control, value FROM recording_inputs
             WHERE recording_id = ?1 ORDER BY read_number",
            )
            .map_err(database_error)?;
        let mut rows = select.query([id]).map_err(database_error)?;
        let mut changes = Vec::new();
        while let Some(row) = rows.next().map_err(database_error)? {
            let control: String = row.get(1).map_err(database_error)?;
            changes.push(InputChange {
                read: recorded_count(row.get(0).map_err(database_error)?)?,
                control: control.parse()?,
                value: row.get(2).map_err(database_error)?,
            });
        }
        Ok(Some(SavedGame {
            id,
            snapshot,
            inputs: GameplayInputs {
                frames: recorded_count(frames)?,
                reads: recorded_count(reads)?,
                changes,
            },
        }))
    }
}

fn database_error(error: rusqlite::Error) -> String {
    format!("player database: {error}")
}

fn sqlite_integer(count: u64) -> Result<i64, String> {
    i64::try_from(count).map_err(|_| "recording count exceeds SQLite integer range".into())
}

fn recorded_count(count: i64) -> Result<u64, String> {
    u64::try_from(count).map_err(|_| "negative recording count".into())
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use adventure_trace::Control;

    use super::*;

    #[test]
    fn wins_and_sparse_inputs_commit_together_and_rotate() {
        let mut store = PlayerStore::initialize(Connection::open_in_memory().unwrap()).unwrap();
        assert!(store.random_demo(None).unwrap().is_none());
        let game = |control| CompletedGame {
            started_at: SystemTime::now(),
            game: Game::Three,
            left_difficulty: Difficulty::A,
            right_difficulty: Difficulty::B,
            snapshot: "{}".into(),
            ending: Ending::Reset,
            inputs: GameplayInputs {
                frames: 4,
                reads: 30,
                changes: vec![InputChange {
                    read: 10,
                    control,
                    value: 1,
                }],
            },
        };
        assert!(store.save(game(Control::Color)).is_err());
        assert!(store.random_demo(None).unwrap().is_none());

        store.save(game(Control::Fire)).unwrap();
        let first = store.random_demo(None).unwrap().unwrap();
        assert_eq!(first.inputs.changes[0].control, Control::Fire);
        assert_eq!(first.inputs.frames, 4);
        assert_eq!(
            store.random_demo(Some(first.id)).unwrap().unwrap().id,
            first.id
        );
        store.save(game(Control::Reset)).unwrap();
        let second = store.random_demo(Some(first.id)).unwrap().unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(second.inputs.changes[0].control, Control::Reset);
    }
}
