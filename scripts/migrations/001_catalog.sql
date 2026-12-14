CREATE TABLE providers (
    id TEXT PRIMARY KEY
) STRICT;

CREATE TABLE accounts (
    id INTEGER PRIMARY KEY,
    provider TEXT NOT NULL REFERENCES providers(id),
    subject TEXT NOT NULL,
    display_name TEXT NOT NULL,
    UNIQUE (provider, subject)
) STRICT;

CREATE TABLE artists (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE NOT NULL
) STRICT;

CREATE TABLE albums (
    id INTEGER PRIMARY KEY,
    artist_id INTEGER NOT NULL REFERENCES artists(id),
    title TEXT NOT NULL,
    UNIQUE (artist_id, title)
) STRICT;
CREATE INDEX albums_title ON albums(title);

CREATE TABLE tracks (
    rid INTEGER PRIMARY KEY,
    id TEXT UNIQUE NOT NULL,
    title TEXT NOT NULL,
    album_id INTEGER NOT NULL REFERENCES albums(id),
    duration_ms INTEGER NOT NULL CHECK (duration_ms >= 0),
    artwork TEXT,
    edited INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE INDEX tracks_album ON tracks(album_id);
CREATE INDEX tracks_title ON tracks(title COLLATE NOCASE, id);

CREATE TABLE track_sources (
    provider TEXT NOT NULL REFERENCES providers(id),
    source_id TEXT NOT NULL,
    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    format TEXT NOT NULL,
    quality TEXT NOT NULL,
    preferred INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (provider, source_id)
) STRICT;
CREATE UNIQUE INDEX preferred_source ON track_sources(track_id) WHERE preferred = 1;
CREATE INDEX source_track ON track_sources(track_id);

CREATE TABLE local_files (
    track_id TEXT PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    path TEXT NOT NULL CHECK (path GLOB 'music/?*' AND instr(path, '..') = 0)
) STRICT;
CREATE INDEX local_files_path ON local_files(path);

CREATE TABLE playlists (
    id INTEGER PRIMARY KEY,
    name TEXT UNIQUE NOT NULL CHECK (length(trim(name)) BETWEEN 1 AND 256)
) STRICT;
CREATE TABLE playlist_tracks (
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, track_id),
    UNIQUE (playlist_id, position)
) STRICT;
CREATE INDEX playlist_track ON playlist_tracks(track_id);

CREATE TABLE favorites (
    track_id TEXT PRIMARY KEY REFERENCES tracks(id) ON DELETE CASCADE,
    created INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;

CREATE TABLE playback_history (
    id INTEGER PRIMARY KEY,
    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    played_at INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
CREATE INDEX history_track ON playback_history(track_id);

CREATE TABLE playback_queue (
    slot INTEGER PRIMARY KEY,
    track_id TEXT NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    position_ms INTEGER CHECK (position_ms >= 0)
) STRICT;
CREATE INDEX queue_track ON playback_queue(track_id);
CREATE INDEX queue_position ON playback_queue(slot) WHERE position_ms IS NOT NULL;

CREATE TABLE downloads (
    id TEXT PRIMARY KEY,
    data TEXT NOT NULL CHECK (json_valid(data))
) STRICT;

CREATE VIEW catalog AS
SELECT t.rowid AS rid, t.id, s.provider, s.source_id, t.title, ar.name AS artist,
       a.title AS album, t.duration_ms, s.format, s.quality, t.artwork, l.path,
       f.track_id IS NOT NULL AS favorite
FROM tracks t
JOIN albums a ON t.album_id = a.id
JOIN artists ar ON a.artist_id = ar.id
JOIN track_sources s ON s.track_id = t.id AND s.preferred = 1
LEFT JOIN local_files l ON l.track_id = t.id
LEFT JOIN favorites f ON f.track_id = t.id;

CREATE VIRTUAL TABLE track_search USING fts5(title, artist, album, tokenize='unicode61 remove_diacritics 2');

CREATE TRIGGER index_track AFTER INSERT ON tracks BEGIN
    INSERT INTO track_search(rowid, title, artist, album)
    SELECT new.rowid, new.title, ar.name, a.title
    FROM albums a JOIN artists ar ON ar.id = a.artist_id WHERE a.id = new.album_id;
END;
CREATE TRIGGER reindex_track AFTER UPDATE OF title, album_id ON tracks
WHEN old.title != new.title OR old.album_id != new.album_id BEGIN
    DELETE FROM track_search WHERE rowid = old.rowid;
    INSERT INTO track_search(rowid, title, artist, album)
    SELECT new.rowid, new.title, ar.name, a.title
    FROM albums a JOIN artists ar ON ar.id = a.artist_id WHERE a.id = new.album_id;
END;
CREATE TRIGGER unindex_track AFTER DELETE ON tracks BEGIN
    DELETE FROM track_search WHERE rowid = old.rowid;
END;
