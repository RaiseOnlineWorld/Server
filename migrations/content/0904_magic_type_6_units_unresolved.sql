-- P9-464 follow-up: content 0570 wrote the units of three columns of the transformation table into their comments
-- (the model scale and the chance in percent, the lifetime in seconds; RE in
-- docs/phase-9/re-p9-464-server-updateskilltype6-transform-table.md). The mapping keeps them `unresolved`, because a
-- known unit must be part of the column name (check-mappings), so the comments follow the mapping; the RE units stay
-- in the mapping's basis and the table document.
COMMENT ON COLUMN content.magic_type_6.size IS 'Rise: Size; unit: unresolved';
COMMENT ON COLUMN content.magic_type_6.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.magic_type_6.skill_success_rate IS 'Rise: SkillSuccessRate; unit: unresolved';
