CREATE TABLE "providers" (
    "id" TEXT NOT NULL,
    "kind" TEXT NOT NULL,
    "name" TEXT NOT NULL,
    "base_url" TEXT,
    "created_at" BIGINT NOT NULL,
    "legacy_api_key" TEXT,
    PRIMARY KEY ("id")
)
-- #[toasty::breakpoint]
CREATE TABLE "app_settings" (
    "key" TEXT NOT NULL,
    "value" TEXT NOT NULL,
    PRIMARY KEY ("key")
)
-- #[toasty::breakpoint]
ALTER TABLE "conversations" ADD COLUMN "model_provider_id" TEXT
-- #[toasty::breakpoint]
ALTER TABLE "conversations" ADD COLUMN "model" TEXT
-- #[toasty::breakpoint]
-- Old configs held one `vendor/model` reference; the vendor becomes the kind.
-- `openai` with a base URL meant an OpenAI-compatible server, and vendors
-- without a kind of their own keep working only as OpenAI-compatible.
-- The key moves to the keychain at startup.
INSERT INTO "providers" ("id", "kind", "name", "base_url", "created_at", "legacy_api_key")
SELECT
    'legacy-' || "id",
    "kind",
    CASE "kind"
        WHEN 'openai' THEN 'OpenAI'
        WHEN 'anthropic' THEN 'Anthropic'
        WHEN 'gemini' THEN 'Gemini'
        WHEN 'openrouter' THEN 'OpenRouter'
        WHEN 'ollama' THEN 'Ollama'
        WHEN 'deepseek' THEN 'DeepSeek'
        ELSE 'OpenAI-compatible'
    END,
    "base_url",
    CAST((julianday('now') - 2440587.5) * 86400000 AS INTEGER) + "id",
    NULLIF(TRIM("api_key"), '')
FROM (
    SELECT
        "id",
        "api_key",
        "base_url",
        CASE
            WHEN "vendor" = 'openai' AND "base_url" IS NOT NULL THEN 'openaiCompatible'
            WHEN "vendor" IN ('openai', 'anthropic', 'openrouter', 'ollama', 'deepseek') THEN "vendor"
            WHEN "vendor" IN ('gemini', 'gcp.gemini') THEN 'gemini'
            ELSE 'openaiCompatible'
        END AS "kind"
    FROM (
        SELECT
            "id",
            "api_key",
            NULLIF(TRIM("base_url"), '') AS "base_url",
            SUBSTR("model", 1, INSTR("model", '/') - 1) AS "vendor"
        FROM "ai_configs"
    )
)
-- #[toasty::breakpoint]
INSERT INTO "app_settings" ("key", "value")
SELECT 'default_provider_id', 'legacy-' || "id" FROM "ai_configs" ORDER BY "id" LIMIT 1
-- #[toasty::breakpoint]
INSERT INTO "app_settings" ("key", "value")
SELECT 'default_model', SUBSTR("model", INSTR("model", '/') + 1) FROM "ai_configs" ORDER BY "id" LIMIT 1
-- #[toasty::breakpoint]
DROP TABLE "ai_configs"
