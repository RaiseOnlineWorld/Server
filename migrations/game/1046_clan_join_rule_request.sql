-- K424 (1) (2027-01-01, user), review r2-persistence-2: a clan's join rule (application_type) is the selected index
-- of the client's combo box, 0 Join, 1 Request, 2 Decline (RE-2.2; catalog facts socketio.clan.application_type).
-- Before Phase 11 a clan founded in game stored 0 from the old Recruitment default, which then meant nothing
-- (every application waited for the leader); since Phase 11, 0 is Join and an applicant joins at once. The clans
-- that hold 0 from before Phase 11 become Request, the client's default; Request and Decline stay.
UPDATE game.clan SET application_type = 1 WHERE application_type = 0;
