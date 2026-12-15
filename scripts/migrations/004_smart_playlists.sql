CREATE TABLE smart_playlists (
    playlist_id INTEGER PRIMARY KEY REFERENCES playlists(id) ON DELETE CASCADE,
    source_id INTEGER REFERENCES playlists(id) ON DELETE RESTRICT,
    rule TEXT NOT NULL CHECK (
        length(rule) <= 32768 AND json_valid(rule) AND json_type(rule) = 'object'
    ),
    CHECK (source_id IS NULL OR source_id <> playlist_id)
) STRICT;
CREATE INDEX smart_source ON smart_playlists(source_id) WHERE source_id IS NOT NULL;
