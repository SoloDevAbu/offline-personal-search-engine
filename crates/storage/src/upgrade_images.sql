ALTER TABLE settings ADD COLUMN images INTEGER NOT NULL DEFAULT 1 CHECK(images IN (0,1));
UPDATE settings SET images=0 WHERE cap=0;
