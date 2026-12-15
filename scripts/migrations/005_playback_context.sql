CREATE TABLE playback_context_tracks (
    slot INTEGER PRIMARY KEY CHECK (slot >= 0),
    bookmark TEXT NOT NULL CHECK (json_valid(bookmark) AND json_type(bookmark) = 'object'),
    shuffled_slot INTEGER CHECK (shuffled_slot >= 0)
) STRICT;

-- Keep the cursor separate so stepping never rewrites the list of bookmarks.
CREATE TABLE playback_context (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    provider TEXT CHECK (
        length(provider) BETWEEN 1 AND 128 AND instr(provider, char(0)) = 0
        AND provider NOT GLOB '*[^a-zA-Z0-9_-]*'
    ),
    queue_slot INTEGER REFERENCES playback_queue(slot) ON DELETE SET NULL,
    current_slot INTEGER NOT NULL REFERENCES playback_context_tracks(slot),
    boundary INTEGER REFERENCES playback_context_tracks(slot)
) STRICT;
