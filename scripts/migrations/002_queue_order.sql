-- NULL keeps the shuffle preference of installs predating saved play order.
-- Zero means sequential playback, positive ranks preserve duplicate slots.
ALTER TABLE playback_queue ADD COLUMN shuffle_rank INTEGER CHECK (shuffle_rank >= 0);
