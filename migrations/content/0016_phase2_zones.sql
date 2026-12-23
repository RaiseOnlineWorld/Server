-- Phase 2 zones (K113 Q6, K122 G8; Phase 2 Task 9): the default level of the zones Lunaskar 2000,
-- Protean 1000 and Death Valley 6000. Data only, no schema change: the seed rows of content.zone_map
-- (migration 0000) get is_default where a capture or the client data proves the live level
-- (zone_map.md decision 5, rewritten). The other levels of these zones stay `candidate` without a
-- default. Evidence: .superpowers/sdd/2026-12-10-phase-2-world/task-9-approval.md section 1a.

UPDATE content.zone_map
SET is_default = true,
    row_status = 'observed',
    row_basis = 'level ChatArea Zone Info says 2000; world map LunaskarKingdom; level_selection candidate; '
        'live level: the c2s 0x05/0x03 gate request of the Lunaskar capture (TCP 22000) carries the GateGUID '
        'of GateActor_Child3_2 (Lunaskar Castle Gate), which only this level holds (the New level''s castle '
        'gate has another GUID); WorldGlobalSettings lists only this level (K122)'
WHERE zone_id = 2000 AND level_path = '/Game/Maps/LunaskarKingdom/L_LunaskarKingdom';

UPDATE content.zone_map
SET is_default = true,
    row_status = 'observed',
    row_basis = 'level ChatArea Zone Info says 6000; world map IsleOfConquest_Revize; level_selection candidate; '
        'live level: the c2s 0x05/0x03 gate request of the Death Valley capture (TCP 26000) carries the '
        'GateGUID of GateActor_Child2 (Lunaskar Gate), which only this level holds; whether the zone rotates '
        'its levels is not known (K122)'
WHERE zone_id = 6000 AND level_path = '/Game/Maps/DeathValley/L_IsleOfConquest_Revize';

UPDATE content.zone_map
SET is_default = true,
    row_status = 'verified',
    row_basis = 'level ChatArea Zone Info says 1000; world map ProteanKingdomNew; level_selection candidate; '
        'live level by client data (no capture): the only Protean world map (DA_WorldMap_ProteanKingdomNew) '
        'has mapPackage /Game/Maps/ProteanKingdom/L_ProteanKingdom, WorldGlobalSettings lists only this '
        'level, and the six gates of L_ProteanKingdomNew have no destination (K122)'
WHERE zone_id = 1000 AND level_path = '/Game/Maps/ProteanKingdom/L_ProteanKingdom';
