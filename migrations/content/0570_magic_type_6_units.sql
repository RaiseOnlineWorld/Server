-- P9-464 (K371 (2), K383 G7): the units of three columns of the transformation table, from the client's own
-- table rows (docs/phase-9/re-p9-464-server-updateskilltype6-transform-table.md): the model scale and the
-- chance in percent, the lifetime in seconds. The GM window edits these three (content.imported_value_override).
COMMENT ON COLUMN content.magic_type_6.size IS 'Rise: Size; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_6.duration IS 'Rise: Duration; unit: seconds';
COMMENT ON COLUMN content.magic_type_6.skill_success_rate IS 'Rise: SkillSuccessRate; unit: percent x 1';
