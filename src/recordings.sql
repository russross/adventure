CREATE TABLE recordings (
    id INTEGER PRIMARY KEY,
    started_at INTEGER NOT NULL,
    game_number INTEGER NOT NULL CHECK (game_number BETWEEN 1 AND 3),
    left_difficulty INTEGER NOT NULL CHECK (left_difficulty IN (0, 1)),
    right_difficulty INTEGER NOT NULL CHECK (right_difficulty IN (0, 1)),
    snapshot TEXT NOT NULL CHECK (json_valid(snapshot)),
    frames INTEGER NOT NULL CHECK (frames >= 0),
    reads INTEGER NOT NULL CHECK (reads >= 0),
    ending TEXT NOT NULL CHECK (ending IN ('victory', 'select', 'reset', 'quit'))
) STRICT;

CREATE TABLE recording_inputs (
    recording_id INTEGER NOT NULL REFERENCES recordings ON DELETE CASCADE,
    read_number INTEGER NOT NULL CHECK (read_number >= 0),
    control TEXT NOT NULL CHECK (control <> 'color'),
    value INTEGER NOT NULL CHECK (value BETWEEN 0 AND 15),
    PRIMARY KEY (recording_id, read_number)
) WITHOUT ROWID, STRICT;

PRAGMA user_version = 1;
