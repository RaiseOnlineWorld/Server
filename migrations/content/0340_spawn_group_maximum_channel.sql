-- Phase 7 Task 8 (G-P3-40): a spawn group can stand on the first channels of a zone only.
--
-- channel_number names one channel. The official rule for the four skill book bosses of Death Valley is
-- "channels 1 and 2" (patch note 9.0.4), which one number cannot say, and a point belongs to one group, so
-- two groups cannot say it either. NULL, the value of every row, changes nothing.

ALTER TABLE content.spawn_group
    ADD COLUMN maximum_channel_number smallint,
    ADD CONSTRAINT spawn_group_maximum_channel_number_check
        CHECK (maximum_channel_number IS NULL OR maximum_channel_number >= 1);

COMMENT ON COLUMN content.spawn_group.maximum_channel_number IS 'server: new';
