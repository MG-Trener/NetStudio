ALTER TABLE ftp_profiles ADD COLUMN security_mode TEXT NOT NULL DEFAULT 'plain' CHECK(security_mode IN ('plain','explicit','implicit'));
