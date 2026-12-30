ALTER TABLE "events" ADD COLUMN "paused" boolean DEFAULT false NOT NULL;--> statement-breakpoint
ALTER TABLE "households" ADD COLUMN "change_id" uuid DEFAULT gen_random_uuid() NOT NULL;
--> statement-breakpoint
-- The cursor and wake-up commit together. Only a routing key goes on the
-- database channel. Clients never get a channel name or choose a household.
CREATE FUNCTION signal_household_change(target uuid) RETURNS void LANGUAGE plpgsql AS $$
BEGIN
  IF target IS NOT NULL THEN
    UPDATE households SET change_id = gen_random_uuid() WHERE id = target;
    PERFORM pg_notify('bubsie_household_change', target::text);
  END IF;
END;
$$;
--> statement-breakpoint
CREATE FUNCTION signal_family_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP <> 'INSERT' THEN
    PERFORM signal_household_change(OLD.household_id);
  END IF;
  IF TG_OP = 'INSERT' OR (TG_OP = 'UPDATE' AND NEW.household_id IS DISTINCT FROM OLD.household_id) THEN
    PERFORM signal_household_change(NEW.household_id);
  END IF;
  RETURN NULL;
END;
$$;
--> statement-breakpoint
CREATE TRIGGER household_membership_change AFTER INSERT OR UPDATE OF household_id OR DELETE ON users
FOR EACH ROW EXECUTE FUNCTION signal_family_change();
--> statement-breakpoint
CREATE TRIGGER household_baby_change AFTER INSERT OR UPDATE OR DELETE ON babies
FOR EACH ROW EXECUTE FUNCTION signal_family_change();
--> statement-breakpoint
CREATE FUNCTION signal_event_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  PERFORM signal_household_change(household_id)
  FROM babies WHERE id = COALESCE(NEW.baby_id, OLD.baby_id) AND archived_at IS NULL;
  RETURN NULL;
END;
$$;
--> statement-breakpoint
CREATE TRIGGER household_event_change AFTER INSERT OR UPDATE OR DELETE ON events
FOR EACH ROW EXECUTE FUNCTION signal_event_change();
