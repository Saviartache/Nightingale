-- Earlier contexts did not distinguish searches from playlists.
ALTER TABLE playback_context ADD COLUMN search_end INTEGER CHECK (search_end >= 0);
