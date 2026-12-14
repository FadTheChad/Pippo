ALTER TABLE "messages" ADD COLUMN "sequence" INTEGER;
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX "index_messages_by_conversation_id_and_sequence" ON "messages" ("conversation_id", "sequence");
-- #[toasty::breakpoint]
ALTER TABLE "notes" ADD COLUMN "part_limit" INTEGER;
-- #[toasty::breakpoint]
ALTER TABLE "notes" ADD COLUMN "instructions" TEXT;
-- #[toasty::breakpoint]
CREATE TABLE "note_parts" (
    "id" TEXT NOT NULL,
    "note_id" TEXT NOT NULL,
    "position" INTEGER NOT NULL,
    "content" TEXT NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX "index_note_parts_by_note_id_and_position" ON "note_parts" ("note_id", "position");
