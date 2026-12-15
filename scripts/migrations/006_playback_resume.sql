ALTER TABLE playback_queue ADD COLUMN resume INTEGER NOT NULL DEFAULT 0
    CHECK (resume = 0 OR (resume = 1 AND position_ms IS NOT NULL));
