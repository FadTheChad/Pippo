CREATE TABLE "reply_variants" (
    "id" TEXT NOT NULL,
    "conversation_id" TEXT NOT NULL,
    "user_id" TEXT NOT NULL,
    "user_text" TEXT NOT NULL,
    "parts" TEXT NOT NULL,
    "created_at" INTEGER NOT NULL,
    PRIMARY KEY ("id")
);
-- #[toasty::breakpoint]
CREATE INDEX "index_reply_variants_by_conversation_id" ON "reply_variants" ("conversation_id");
-- #[toasty::breakpoint]
CREATE INDEX "index_reply_variants_by_user_id" ON "reply_variants" ("user_id");
