ALTER TABLE ftp_profiles ADD COLUMN local_directory TEXT NOT NULL DEFAULT '';
ALTER TABLE ftp_profiles ADD COLUMN remote_directory TEXT NOT NULL DEFAULT '';
