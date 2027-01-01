CREATE TABLE "timer_push" (
	"auth" text NOT NULL,
	"expires_at" timestamp with time zone NOT NULL,
	"household_id" uuid NOT NULL,
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid(),
	"pending" uuid,
	"public_key" text NOT NULL,
	"send_at" timestamp with time zone,
	"topic" text NOT NULL UNIQUE,
	"user_id" uuid NOT NULL
);
--> statement-breakpoint
CREATE INDEX "timer_push_household" ON "timer_push" ("household_id");--> statement-breakpoint
CREATE INDEX "timer_push_due" ON "timer_push" ("send_at");--> statement-breakpoint
ALTER TABLE "timer_push" ADD CONSTRAINT "timer_push_household_id_households_id_fkey" FOREIGN KEY ("household_id") REFERENCES "households"("id") ON DELETE CASCADE;--> statement-breakpoint
ALTER TABLE "timer_push" ADD CONSTRAINT "timer_push_user_id_users_id_fkey" FOREIGN KEY ("user_id") REFERENCES "users"("id") ON DELETE CASCADE;