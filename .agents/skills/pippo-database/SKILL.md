---
name: pippo-database
description: Modify Toasty models, SQLite queries, migrations or storage recovery.
---

Start with the aggregate and its callers. Keep transactions short; never hold one across inference. Use the generator documented in README.md and commit migration, snapshot and history together. Test fresh and upgraded schemas, rollback, cross-book isolation and interrupted file staging. For search, verify literal wildcards, non-ASCII text, ordering and exclusion of hidden parts.
