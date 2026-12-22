ALTER TABLE settings ADD COLUMN images INTEGER NOT NULL DEFAULT 1 CHECK(images IN (0,1));
UPDATE settings SET images=0 WHERE cap=0;
CREATE TABLE images(
 file INTEGER PRIMARY KEY REFERENCES files ON DELETE CASCADE,
 format TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, rotation INTEGER NOT NULL,
 transparent INTEGER, animated INTEGER, frames INTEGER, space TEXT,
 make TEXT, model TEXT, taken INTEGER, iso INTEGER, aperture REAL, exposure REAL, focal REAL,
 brightness INTEGER, saturation INTEGER, grayscale INTEGER
);
CREATE INDEX pixels ON images(width,height);
CREATE INDEX capture ON images(taken) WHERE taken IS NOT NULL;
CREATE TABLE swatches(
 file INTEGER REFERENCES images ON DELETE CASCADE, slot INTEGER CHECK(slot BETWEEN 0 AND 4),
 rgb INTEGER NOT NULL, weight INTEGER NOT NULL,
 l INTEGER NOT NULL, a INTEGER NOT NULL, b INTEGER NOT NULL,
 bucket INTEGER GENERATED ALWAYS AS (((a+512)/64)*32+(b+512)/64) VIRTUAL,
 PRIMARY KEY(file,slot)
) WITHOUT ROWID;
-- Include RGB for exact matches and to prevent a primary-key seek per
-- candidate on WITHOUT ROWID tables with a generated column.
CREATE INDEX gamut ON swatches(bucket,l,a,b,weight,rgb);
PRAGMA user_version=4;
