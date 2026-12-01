-- A chat label carries at most three award badges, the ones its owner picks
-- in Settings, Tweaks, Chat badges (`users.settings.chat_badges`, absent
-- for the automatic first three). The old hide list is not read any more,
-- so the rows stop carrying it, and anyone who hid badges starts on auto.
UPDATE users
SET settings = settings - 'hidden_award_categories',
    updated = current_timestamp
WHERE settings ? 'hidden_award_categories';
