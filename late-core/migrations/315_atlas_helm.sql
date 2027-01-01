-- A helm that went to another session, or that its session left, is on no
-- map: who it is about goes along, as with a report that was read, and only
-- what holds that captain reads them again. A helm taken from nobody is
-- news to nobody.
CREATE TRIGGER atlas_captains_helm
    AFTER UPDATE ON atlas_captains
    FOR EACH ROW
    WHEN (OLD.lease_id IS NOT NULL AND OLD.lease_id IS DISTINCT FROM NEW.lease_id)
    EXECUTE FUNCTION notify_atlas_captain_changed();
