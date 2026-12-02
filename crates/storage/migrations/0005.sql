ALTER TABLE ssh_profiles ADD COLUMN auth_method TEXT NOT NULL DEFAULT 'password' CHECK (auth_method IN ('password','key'));
