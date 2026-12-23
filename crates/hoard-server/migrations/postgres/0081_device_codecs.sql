-- Client-advertised blob encodings per device (from `x-hoard-codecs`).
-- NULL means an older client that does not send the header; the server infers
-- its supported encodings from `app_version` so mixed-version accounts always
-- stay compatible.
ALTER TABLE devices ADD COLUMN IF NOT EXISTS codecs text[];
