-- K409 (10) (user 2026-12-29): the registration of an event with rooms opens 4 minutes before its start (Crystal
-- Fortress War, Blood Valley, Mount Race, Inferno Temple and Deathmatch); no official text names one, so the value
-- stays guessed. It replaces our 10 minutes. A new database gets 4 from the seed (EventSettingKey, crates/ro-content/src/mechanic/event.rs); a
-- value the operator has changed already is kept.
UPDATE content.mechanic_setting SET value = 4,
    source = 'user decision K409 (10) (2026-12-29): the registration opens 4 minutes before the start; no official text names one (guessed)'
WHERE setting_key = 'EventRegistrationLeadMinutes' AND value = 10;
