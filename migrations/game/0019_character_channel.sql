-- Decision K127 (2026-12-10; K121 U-4): a character keeps its main zone in game.character.zone_id
-- (the foreign key to content.zone_definition stays: channels are not zone rows) and the channel
-- it was last on in game.character.channel. At login the stored channel is taken when it is open
-- and has a seat, otherwise fill-first. NULL = never saved on a channel (taken as channel 1 of the
-- zone). No foreign key is added (K109 unchanged).

ALTER TABLE game.character
    ADD COLUMN channel smallint,
    ADD CONSTRAINT character_channel_check CHECK (channel IS NULL OR channel >= 1);

COMMENT ON COLUMN game.character.channel IS 'server: new';
