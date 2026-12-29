CREATE TABLE "event_receipts" (
	"baby_id" uuid,
	"command" text NOT NULL,
	"error" text,
	"event_id" uuid NOT NULL,
	"id" uuid PRIMARY KEY,
	"logged_by_id" uuid,
	"snapshot" jsonb,
	"user_id" uuid NOT NULL,
	"version" integer
);
--> statement-breakpoint
CREATE TABLE "event_tombstones" (
	"baby_id" uuid NOT NULL,
	"id" uuid PRIMARY KEY,
	"version" integer NOT NULL
);
--> statement-breakpoint
ALTER TABLE "events" ADD COLUMN "version" integer DEFAULT 1 NOT NULL;--> statement-breakpoint
ALTER TABLE "event_receipts" ADD CONSTRAINT "event_receipts_baby_id_babies_id_fkey" FOREIGN KEY ("baby_id") REFERENCES "babies"("id") ON DELETE CASCADE;--> statement-breakpoint
ALTER TABLE "event_receipts" ADD CONSTRAINT "event_receipts_logged_by_id_users_id_fkey" FOREIGN KEY ("logged_by_id") REFERENCES "users"("id") ON DELETE CASCADE;--> statement-breakpoint
ALTER TABLE "event_receipts" ADD CONSTRAINT "event_receipts_user_id_users_id_fkey" FOREIGN KEY ("user_id") REFERENCES "users"("id") ON DELETE CASCADE;--> statement-breakpoint
ALTER TABLE "event_tombstones" ADD CONSTRAINT "event_tombstones_baby_id_babies_id_fkey" FOREIGN KEY ("baby_id") REFERENCES "babies"("id") ON DELETE CASCADE;
--> statement-breakpoint
CREATE FUNCTION advance_event_version() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE' THEN
    INSERT INTO event_tombstones (id, baby_id, version)
    VALUES (OLD.id, OLD.baby_id, OLD.version + 1);
    RETURN OLD;
  END IF;
  NEW.version := OLD.version + 1;
  RETURN NEW;
END;
$$;
--> statement-breakpoint
CREATE TRIGGER advance_event_version BEFORE UPDATE OR DELETE ON events
FOR EACH ROW EXECUTE FUNCTION advance_event_version();
