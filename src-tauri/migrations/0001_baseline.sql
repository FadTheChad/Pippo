CREATE TABLE IF NOT EXISTS "ai_configs" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "model" TEXT NOT NULL,
    "api_key" TEXT NOT NULL,
    "base_url" TEXT
)
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "conversations" (
    "id" TEXT NOT NULL,
    "title" TEXT NOT NULL,
    "pinned" BOOLEAN NOT NULL,
    "created_at" BIGINT NOT NULL,
    "updated_at" BIGINT NOT NULL,
    PRIMARY KEY ("id")
)
-- #[toasty::breakpoint]
CREATE TABLE IF NOT EXISTS "stored_messages" (
    "id" TEXT NOT NULL,
    "conversation_id" TEXT NOT NULL,
    "role" TEXT NOT NULL,
    "content" TEXT NOT NULL,
    "reasoning" TEXT,
    "tool_calls" TEXT,
    "created_at" BIGINT NOT NULL,
    PRIMARY KEY ("id")
)
-- #[toasty::breakpoint]
CREATE INDEX IF NOT EXISTS "index_stored_messages_by_conversation_id" ON "stored_messages" ("conversation_id")