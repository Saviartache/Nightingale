CREATE TABLE artwork_previews (
    digest BLOB NOT NULL UNIQUE CHECK(length(digest) = 32),
    rgba BLOB NOT NULL CHECK(length(rgba) = 256)
) STRICT;

-- Keep at most 2 MiB of raw 8x8 pixels, including transient search results.
CREATE TRIGGER limit_artwork_previews AFTER INSERT ON artwork_previews
WHEN new.rowid > 8192 BEGIN
    DELETE FROM artwork_previews WHERE rowid <= new.rowid - 8192;
END;
