-- A bout outlives its card. The card is a chat line its challenger wrote, so
-- its author can delete it, and the cascade took the bout's row with it: the
-- loss left the record, the rest was over, and a bout still playing no longer
-- held the rug. The line going now only unlinks it.
ALTER TABLE pet_spars ALTER COLUMN message_id DROP NOT NULL;
ALTER TABLE pet_spars DROP CONSTRAINT pet_spars_message_id_fkey;
ALTER TABLE pet_spars
    ADD CONSTRAINT pet_spars_message_id_fkey
    FOREIGN KEY (message_id) REFERENCES chat_messages(id) ON DELETE SET NULL;

-- When a bout's card shows how it ended. The winner is stored when the bout
-- is posted, so a record read before this would say it ahead of the card.
ALTER TABLE pet_spars ADD COLUMN settles_at TIMESTAMPTZ;
UPDATE pet_spars SET settles_at = created + interval '61 seconds';
ALTER TABLE pet_spars ALTER COLUMN settles_at SET NOT NULL;
