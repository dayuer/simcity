ALTER TABLE nights
    ADD COLUMN client_checkpoints JSONB,
    ADD COLUMN server_checkpoints JSONB,
    ADD COLUMN checkpoint_ticks INTEGER;
