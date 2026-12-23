-- Phase 4 Task 33 (K219 (6); user, 2026-12-22): no daily free time of the ROW Assistant, as the official
-- game since patch 14.0.0 (July 2026); the client's premium table holds 0 hours for every premium. It
-- replaces the 120 minutes of content/0090 (K211). Time comes from Magic Puppet and Power Up only.

UPDATE content.mechanic_setting SET
    value = 0,
    status = 'verified',
    source = 'K219 (6) (user, 2026-12-22): none, as the official game since patch 14.0.0 (July 2026) and the client''s premium table (0 hours for every premium)'
WHERE setting_key = 'HelperFreeDailyMinutes';
