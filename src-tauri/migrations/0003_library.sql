CREATE TABLE "books" (
    "id" TEXT NOT NULL,
    "title" TEXT NOT NULL,
    "author" TEXT,
    "file_name" TEXT NOT NULL,
    "page_count" BIGINT NOT NULL,
    "created_at" BIGINT NOT NULL,
    "updated_at" BIGINT NOT NULL,
    PRIMARY KEY ("id")
)
-- #[toasty::breakpoint]
CREATE TABLE "book_sections" (
    "id" TEXT NOT NULL,
    "book_id" TEXT NOT NULL,
    "parent_id" TEXT,
    "position" BIGINT NOT NULL,
    "depth" BIGINT NOT NULL,
    "title" TEXT NOT NULL,
    "start_page" BIGINT NOT NULL,
    "end_page" BIGINT NOT NULL,
    "text" TEXT NOT NULL,
    "char_count" BIGINT NOT NULL,
    PRIMARY KEY ("id")
)
-- #[toasty::breakpoint]
CREATE INDEX "index_book_sections_by_book_id" ON "book_sections" ("book_id")
-- #[toasty::breakpoint]
CREATE TABLE "notes" (
    "id" TEXT NOT NULL,
    "book_id" TEXT NOT NULL,
    "title" TEXT NOT NULL,
    "content" TEXT NOT NULL,
    "section_ids" TEXT NOT NULL,
    "status" TEXT NOT NULL,
    "model_provider_id" TEXT,
    "model" TEXT,
    "created_at" BIGINT NOT NULL,
    "updated_at" BIGINT NOT NULL,
    PRIMARY KEY ("id")
)
-- #[toasty::breakpoint]
CREATE INDEX "index_notes_by_book_id" ON "notes" ("book_id")
