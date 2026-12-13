-- Stable keys for imported cards (Anki note GUID and card ordinal) and imported
-- DSA solves, so importing the same file again skips what is already there.
ALTER TABLE review_item ADD COLUMN import_key text UNIQUE CHECK (char_length(import_key) <= 300);
ALTER TABLE study_session ADD COLUMN import_key text UNIQUE CHECK (char_length(import_key) <= 600);
