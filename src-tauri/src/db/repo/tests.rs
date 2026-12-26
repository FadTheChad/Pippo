use super::*;
use crate::db::models::*;
use toasty::{Db, Json};

async fn test_db() -> Db {
    crate::db::open_url("sqlite::memory:").await.unwrap()
}

async fn insert_conversation(db: &Db, id: &str) {
    let mut db = db.clone();
    Conversation::create()
        .id(id)
        .title("Test chat")
        .pinned(false)
        .created_at(0)
        .updated_at(0)
        .exec(&mut db)
        .await
        .unwrap();
}

async fn insert_message(db: &Db, id: &str, conversation_id: &str, created_at: i64) {
    let mut db = db.clone();
    Message::create()
        .id(id)
        .conversation_id(conversation_id)
        .role(MessageRole::User)
        .parts(Json(vec![MessagePart::Text { text: id.into() }]))
        .created_at(created_at)
        .sequence(Some(created_at))
        .exec(&mut db)
        .await
        .unwrap();
}

async fn message_ids(db: &Db, conversation_id: &str) -> Vec<String> {
    list_messages(db, conversation_id)
        .await
        .unwrap()
        .into_iter()
        .map(|message| message.id)
        .collect()
}

async fn conversation(db: &Db, id: &str) -> Option<Conversation> {
    let mut db = db.clone();
    Conversation::filter_by_id(id)
        .first()
        .exec(&mut db)
        .await
        .unwrap()
}

#[tokio::test]
async fn delete_conversation_deletes_only_the_conversation_and_its_messages() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_conversation(&db, "c2").await;
    insert_message(&db, "m1", "c1", 1).await;
    insert_message(&db, "m2", "c1", 2).await;
    insert_message(&db, "other", "c2", 1).await;
    save_project(&db, "c1", "first").await.unwrap();
    save_project(&db, "c2", "second").await.unwrap();

    delete_conversation(&db, "c1").await.unwrap();

    assert!(save_project(&db, "c1", "late picker").await.is_err());
    assert_eq!(saved_project(&db, "c1").await.unwrap(), None);
    assert_eq!(
        saved_project(&db, "c2").await.unwrap().as_deref(),
        Some("second")
    );

    assert!(conversation(&db, "c1").await.is_none());
    assert!(conversation(&db, "c2").await.is_some());
    assert!(message_ids(&db, "c1").await.is_empty());
    assert_eq!(message_ids(&db, "c2").await, ["other"]);
}

#[tokio::test]
async fn delete_conversation_rolls_back_messages_when_conversation_delete_fails() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_message(&db, "m1", "c1", 1).await;
    let mut raw_db = db.clone();
    toasty::sql::statement(
        "CREATE TRIGGER fail_conversation_delete \
         BEFORE DELETE ON conversations WHEN OLD.id = 'c1' \
         BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
    )
    .exec(&mut raw_db)
    .await
    .unwrap();

    save_project(&db, "c1", "original").await.unwrap();
    assert!(delete_conversation(&db, "c1").await.is_err());
    assert_eq!(
        saved_project(&db, "c1").await.unwrap().as_deref(),
        Some("original")
    );

    assert!(conversation(&db, "c1").await.is_some());
    assert_eq!(message_ids(&db, "c1").await, ["m1"]);
}

#[tokio::test]
async fn replace_exchange_changes_only_last_turn() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_conversation(&db, "c2").await;
    insert_message(&db, "m1", "c1", 1).await;
    insert_message(&db, "m2", "c1", 2).await;
    add_message(&db, "m3".into(), "c1", MessageRole::Assistant, vec![])
        .await
        .unwrap();
    insert_message(&db, "other", "c2", 4).await;

    replace_exchange(&db, "c1", "m2", "edited".into(), "reply".into(), vec![])
        .await
        .unwrap();

    assert_eq!(message_ids(&db, "c1").await, ["m1", "m2", "reply"]);
    assert_eq!(
        reply_variants(&db, "c1", "m2")
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        ["m3"]
    );
    restore_variant(&db, "c1", "m2", "m3").await.unwrap();
    assert_eq!(message_ids(&db, "c1").await, ["m1", "m2", "m3"]);
    assert_eq!(
        reply_variants(&db, "c1", "m2")
            .await
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>(),
        ["reply"]
    );
    assert_eq!(message_ids(&db, "c2").await, ["other"]);
}

#[tokio::test]
async fn failed_replacement_restores_original_exchange() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_message(&db, "m1", "c1", 1).await;
    insert_message(&db, "m2", "c1", 2).await;
    add_message(&db, "m3".into(), "c1", MessageRole::Assistant, vec![])
        .await
        .unwrap();
    let mut raw_db = db.clone();
    toasty::sql::statement(
        "CREATE TRIGGER fail_message_insert \
         BEFORE INSERT ON messages WHEN NEW.id = 'reply' \
         BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
    )
    .exec(&mut raw_db)
    .await
    .unwrap();

    assert!(
        replace_exchange(&db, "c1", "m2", "edited".into(), "reply".into(), vec![])
            .await
            .is_err()
    );
    assert_eq!(
        list_messages(&db, "c1").await.unwrap()[1].parts.0,
        vec![MessagePart::Text { text: "m2".into() }]
    );

    assert_eq!(message_ids(&db, "c1").await, ["m1", "m2", "m3"]);
}

#[tokio::test]
async fn messages_come_back_oldest_first() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_message(&db, "late", "c1", 3).await;
    insert_message(&db, "early", "c1", 1).await;
    insert_message(&db, "middle", "c1", 2).await;

    assert_eq!(message_ids(&db, "c1").await, ["early", "middle", "late"]);
}

#[tokio::test]
async fn conversations_list_pinned_then_recent() {
    let db = test_db().await;
    let mut conn = db.clone();
    for (id, pinned, updated_at) in [("old", false, 1), ("pin", true, 0), ("new", false, 5)] {
        Conversation::create()
            .id(id)
            .title(id)
            .pinned(pinned)
            .created_at(0)
            .updated_at(updated_at)
            .exec(&mut conn)
            .await
            .unwrap();
    }

    let ids: Vec<_> = list_conversations(&db)
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["pin", "new", "old"]);
}

#[tokio::test]
async fn search_matches_titles_and_messages_case_insensitively() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_conversation(&db, "c2").await;
    insert_conversation(&db, "c3").await;
    insert_message(&db, "Rust Borrow", "c2", 1).await;
    insert_message(&db, "100% sure", "c3", 1).await;

    let ids = |list: Vec<ConversationSearchHit>| {
        list.into_iter()
            .map(|c| c.conversation.id)
            .collect::<Vec<_>>()
    };
    let mut by_title = ids(search_conversations(&db, "TEST").await.unwrap());
    by_title.sort();
    assert_eq!(by_title, ["c1", "c2", "c3"]);
    assert_eq!(
        ids(search_conversations(&db, "borrow").await.unwrap()),
        ["c2"]
    );
    // `%` is matched literally rather than as a wildcard.
    assert_eq!(
        ids(search_conversations(&db, "0% s").await.unwrap()),
        ["c3"]
    );
    assert!(search_conversations(&db, "_orrow")
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn search_hits_include_visible_message_context() {
    let db = test_db().await;
    insert_conversation(&db, "chat").await;
    insert_message(&db, "message", "chat", 1).await;

    let hits = search_conversations(&db, "message").await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].conversation.id, "chat");
    assert_eq!(hits[0].message_id.as_deref(), Some("message"));
    assert_eq!(hits[0].excerpt.as_deref(), Some("message"));

    let title_hits = search_conversations(&db, "Test chat").await.unwrap();
    assert_eq!(title_hits[0].message_id, None);
    let text = format!("{}Kİé end", "東京".repeat(130));
    insert_message(&db, &text, "chat", 2).await;
    for needle in ["é", "END"] {
        let hits = search_conversations(&db, needle).await.unwrap();
        assert!(hits[0].excerpt.as_deref().unwrap().ends_with("Kİé end"));
    }
}

#[tokio::test]
async fn replacement_refuses_foreign_or_earlier_messages() {
    let db = test_db().await;
    insert_conversation(&db, "c1").await;
    insert_conversation(&db, "c2").await;
    insert_message(&db, "m1", "c1", 1).await;
    insert_message(&db, "m2", "c1", 2).await;
    insert_message(&db, "other", "c2", 1).await;

    for id in ["missing", "other", "m1"] {
        assert!(
            replace_exchange(&db, "c1", id, "edited".into(), "reply".into(), vec![])
                .await
                .is_err()
        );
    }

    assert_eq!(message_ids(&db, "c1").await, ["m1", "m2"]);
    assert_eq!(message_ids(&db, "c2").await, ["other"]);
}

fn book(id: &str) -> Create<Book> {
    Book::create()
        .id(id)
        .title(format!("Book {id}"))
        .file_name(format!("{id}.pdf"))
        .page_count(3)
        .created_at(1)
        .updated_at(1)
}

fn section(id: &str, book_id: &str, parent_id: Option<&str>, position: i64) -> Create<BookSection> {
    BookSection::create()
        .id(id)
        .book_id(book_id)
        .parent_id(parent_id.map(str::to_owned))
        .position(position)
        .depth(i64::from(parent_id.is_some()))
        .title(format!("Section {id}"))
        .start_page(position + 1)
        .end_page(position + 1)
        .text(format!("Text {id}"))
        .char_count(6)
}

fn note(id: &str, book_id: &str, status: NoteStatus) -> Create<Note> {
    Note::create()
        .id(id)
        .book_id(book_id)
        .title(format!("Note {id}"))
        .content("")
        .section_ids(Json(Vec::<String>::new()))
        .status(status)
        .created_at(1)
        .updated_at(1)
}

#[tokio::test]
async fn resumable_parts_survive_stop_and_release_on_commit() {
    let db = test_db().await;
    insert_book(&db, book("b"), vec![]).await.unwrap();
    insert_note(
        &db,
        note("n", "b", NoteStatus::Generating).part_limit(Some(128)),
    )
    .await
    .unwrap();
    checkpoint(&db, "n", 0, "first").await.unwrap();
    update_note_content(
        &db,
        "n",
        "first + partial".into(),
        NoteStatus::Cancelled,
        None,
    )
    .await
    .unwrap();
    let (n, skip) = resume_note(&db, "n", "b").await.unwrap();
    assert_eq!((n.content.as_str(), skip), ("first", 1));
    update_note_content(
        &db,
        "n",
        "first + interrupted retry".into(),
        NoteStatus::Cancelled,
        None,
    )
    .await
    .unwrap();
    assert_eq!(get_note(&db, "n").await.unwrap().content, "first + partial");
    resume_note(&db, "n", "b").await.unwrap();
    fail_interrupted_notes(&db).await.unwrap();
    assert_eq!(get_note(&db, "n").await.unwrap().content, "first + partial");
    resume_note(&db, "n", "b").await.unwrap();
    checkpoint(&db, "n", 1, " second").await.unwrap();
    update_note_content(&db, "n", "first second".into(), NoteStatus::Done, None)
        .await
        .unwrap();
    assert!(resume_note(&db, "n", "b").await.is_err());
    assert_eq!(get_note(&db, "n").await.unwrap().content, "first second");
    delete_book(&db, "b").await.unwrap();
    assert!(
        insert_note(&db, note("orphan", "b", NoteStatus::Generating))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn inserts_books_with_sections_and_deletes_all_owned_rows() {
    let db = test_db().await;
    insert_book(
        &db,
        book("b1"),
        vec![
            section("s1", "b1", None, 1),
            section("s2", "b1", Some("s1"), 0),
        ],
    )
    .await
    .unwrap();
    insert_book(&db, book("b2"), vec![section("other", "b2", None, 0)])
        .await
        .unwrap();
    insert_note(&db, note("n1", "b1", NoteStatus::Done))
        .await
        .unwrap();
    insert_note(&db, note("other-note", "b2", NoteStatus::Done))
        .await
        .unwrap();

    assert_eq!(library_counts(&db).await.unwrap()["b1"], (2, 1));
    let sections = list_sections(&db, "b1").await.unwrap();
    assert_eq!(
        sections.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
        ["s2", "s1"]
    );
    assert_eq!(sections[1].text, "Text s1");

    delete_book(&db, "b1").await.unwrap();

    assert!(get_book(&db, "b1").await.is_err());
    assert!(list_sections(&db, "b1").await.unwrap().is_empty());
    assert!(note_outline(&db, "b1").await.unwrap().is_empty());
    assert_eq!(library_counts(&db).await.unwrap()["b2"], (1, 1));
}

#[tokio::test]
async fn delete_book_rolls_back_cascade_on_failure() {
    let db = test_db().await;
    insert_book(&db, book("b1"), vec![section("s1", "b1", None, 0)])
        .await
        .unwrap();
    insert_note(&db, note("n1", "b1", NoteStatus::Done))
        .await
        .unwrap();
    let mut raw_db = db.clone();
    toasty::sql::statement(
        "CREATE TRIGGER fail_book_delete BEFORE DELETE ON books WHEN OLD.id = 'b1' \
         BEGIN SELECT RAISE(ABORT, 'forced failure'); END",
    )
    .exec(&mut raw_db)
    .await
    .unwrap();

    assert!(delete_book(&db, "b1").await.is_err());

    assert_eq!(library_counts(&db).await.unwrap()["b1"], (1, 1));
    assert!(get_book(&db, "b1").await.is_ok());
}

#[tokio::test]
async fn failed_section_insert_rolls_back_entire_import() {
    let db = test_db().await;
    let result = insert_book(
        &db,
        book("a"),
        vec![
            section("same-id", "a", None, 0),
            section("same-id", "a", None, 1),
        ],
    )
    .await;
    assert!(result.is_err());
    assert!(list_books(&db).await.unwrap().is_empty());
    assert!(list_sections(&db, "a").await.unwrap().is_empty());
}

#[tokio::test]
async fn updates_note_content_without_changing_selection() {
    let db = test_db().await;
    insert_book(&db, book("a"), vec![]).await.unwrap();
    let ids = vec!["s2".to_owned(), "s1".to_owned()];
    insert_note(
        &db,
        note("n", "a", NoteStatus::Generating).section_ids(Json(ids.clone())),
    )
    .await
    .unwrap();
    update_note_content(&db, "n", "draft".into(), NoteStatus::Cancelled, None)
        .await
        .unwrap();
    let stored = get_note(&db, "n").await.unwrap();
    assert_eq!(stored.content, "draft");
    assert_eq!(stored.status, NoteStatus::Cancelled);
    assert_eq!(stored.error, None);
    assert_eq!(stored.section_ids.0, ids);
}

#[tokio::test]
async fn fails_only_interrupted_notes() {
    let db = test_db().await;
    insert_book(&db, book("b1"), vec![]).await.unwrap();
    insert_note(&db, note("running", "b1", NoteStatus::Generating))
        .await
        .unwrap();
    insert_note(&db, note("finished", "b1", NoteStatus::Done))
        .await
        .unwrap();
    insert_note(&db, note("stopped", "b1", NoteStatus::Cancelled))
        .await
        .unwrap();

    checkpoint(&db, "running", 0, "kept").await.unwrap();
    assert!(save_note(&db, "running", "Title".into(), "edit".into())
        .await
        .is_err());
    assert_eq!(fail_interrupted_notes(&db).await.unwrap(), 1);
    assert_eq!(fail_interrupted_notes(&db).await.unwrap(), 0);

    let running = get_note(&db, "running").await.unwrap();
    assert_eq!(running.content, "kept");
    assert_eq!(running.status, NoteStatus::Failed);
    assert_eq!(
        running.error.as_deref(),
        Some("Interrupted when Pippo closed.")
    );
    let finished = get_note(&db, "finished").await.unwrap();
    assert_eq!(finished.status, NoteStatus::Done);
    assert_eq!(finished.error, None);
    assert_eq!(
        get_note(&db, "stopped").await.unwrap().status,
        NoteStatus::Cancelled
    );
}

#[tokio::test]
async fn round_trips_ordered_parts_and_only_searches_visible_text() {
    let db = test_db().await;
    insert_conversation(&db, "c").await;
    let parts = vec![
        MessagePart::Reasoning {
            text: "private".into(),
        },
        MessagePart::Tool {
            id: "x".into(),
            name: "lookup".into(),
            arguments: "{}".into(),
            result: None,
            is_error: false,
        },
        MessagePart::Text {
            text: "Quoted \"words\"\n100%".into(),
        },
    ];
    add_message(&db, "m".into(), "c", MessageRole::Assistant, parts.clone())
        .await
        .unwrap();
    let message = list_messages(&db, "c").await.unwrap().pop().unwrap();
    assert_eq!(message.role, MessageRole::Assistant);
    assert_eq!(message.parts.0, parts);
    let hits = search_conversations(&db, "\"words\"\n100%").await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message_id.as_deref(), Some("m"));
    assert_eq!(hits[0].excerpt.as_deref(), Some("Quoted \"words\"\n100%"));
    for not_visible in ["private", "lookup", "isError"] {
        assert!(search_conversations(&db, not_visible)
            .await
            .unwrap()
            .is_empty());
    }
}

#[tokio::test]
async fn search_chat_handles_late_parts_unicode_and_duplicate_hits() {
    let db = test_db().await;
    for (id, title, pinned, updated) in [
        ("old", "KÉY", false, 1),
        ("recent", "Chat", false, 2),
        ("pin", "KÉY", true, 0),
    ] {
        Conversation::create()
            .id(id)
            .title(title)
            .pinned(pinned)
            .created_at(0)
            .updated_at(updated)
            .exec(&mut db.clone())
            .await
            .unwrap();
    }
    let mut parts = vec![MessagePart::Text { text: "a".into() }; 128];
    parts.push(MessagePart::Text {
        text: "KÉY İ".into(),
    });
    parts.push(MessagePart::Reasoning {
        text: "秘密".into(),
    });
    add_message(&db, "many".into(), "recent", MessageRole::Assistant, parts)
        .await
        .unwrap();
    insert_message(&db, "KÉY", "pin", 1).await;
    for query in ["kéy", "K"] {
        let results = search_conversations(&db, query).await.unwrap();
        assert_eq!(
            results
                .iter()
                .map(|c| c.conversation.id.as_str())
                .collect::<Vec<_>>(),
            ["pin", "recent", "old"]
        );
    }
    assert_eq!(
        search_conversations(&db, "I").await.unwrap()[0]
            .conversation
            .id,
        "recent"
    );
    for query in ["秘密", "ak", "aKÉY"] {
        assert!(search_conversations(&db, query).await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn search_sections_ranks_across_pages_before_limiting() {
    let db = test_db().await;
    let mut sections = (0..70)
        .map(|i| section(&format!("z{i}"), "a", None, i))
        .collect::<Vec<_>>();
    sections.push(section("b", "a", None, 1));
    sections.push(section("a", "a", None, 1));
    insert_book(&db, book("a"), sections).await.unwrap();
    insert_book(&db, book("b"), vec![section("other", "b", None, 0)])
        .await
        .unwrap();
    toasty::sql::statement(
        r"UPDATE book_sections SET text = 'KÉY İ %_\' WHERE id IN ('a','b','other','z69')",
    )
    .exec(&mut db.clone())
    .await
    .unwrap();
    for query in ["kéy", "K", "i", r"%_\"] {
        let hits = search_sections(&db, query, Some("a"), 2).await.unwrap();
        assert_eq!(
            hits.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(
            search_sections(&db, query, None, 1).await.unwrap()[0].id,
            "other"
        );
    }
    assert!(search_sections(&db, "kéy", None, 0)
        .await
        .unwrap()
        .is_empty());
    assert!(search_sections(&db, "section", None, 1)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn search_notes_combines_title_and_content_then_limits_in_recency_order() {
    let db = test_db().await;
    insert_book(&db, book("b"), vec![]).await.unwrap();
    for i in (0..70).rev() {
        note(&format!("{i:02}"), "b", NoteStatus::Done)
            .exec(&mut db.clone())
            .await
            .unwrap();
    }
    toasty::sql::statement(r"UPDATE notes SET content = 'KÉY İ %_\' WHERE id < '30'")
        .exec(&mut db.clone())
        .await
        .unwrap();
    toasty::sql::statement(r"UPDATE notes SET title = 'KÉY İ %_\', updated_at = 2 WHERE id = '69'")
        .exec(&mut db.clone())
        .await
        .unwrap();
    let expected = std::iter::once("69".to_owned())
        .chain((0..24).map(|i| format!("{i:02}")))
        .collect::<Vec<_>>();
    for query in ["kéy", "K", "i", r"%_\"] {
        let hits = find_notes(&db, query).await.unwrap();
        assert_eq!(hits.into_iter().map(|n| n.0).collect::<Vec<_>>(), expected);
    }
    assert!(find_notes(&db, "_ote").await.unwrap().is_empty());
}

#[tokio::test]
async fn outlines_counts_and_section_search_respect_book_boundaries() {
    let db = test_db().await;
    assert!(!has_books(&db).await.unwrap());
    insert_book(
        &db,
        book("a"),
        vec![
            section("late", "a", None, 1),
            section("early", "a", None, 0),
        ],
    )
    .await
    .unwrap();
    assert!(has_books(&db).await.unwrap());
    insert_book(&db, book("b"), vec![]).await.unwrap();
    insert_note(&db, note("n", "a", NoteStatus::Done))
        .await
        .unwrap();
    let counts = library_counts(&db).await.unwrap();
    assert_eq!(counts["a"], (2, 1));
    assert_eq!(counts["b"], (0, 0));
    assert_eq!(note_count(&db, "a").await.unwrap(), 1);
    let outline = section_outline(&db, "a").await.unwrap();
    assert_eq!(outline[0].0, "early");
    assert_eq!(outline[1].0, "late");
    let matches = search_sections(&db, "text", Some("a"), 1).await.unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].id, "early");
    assert!(search_sections(&db, "text", Some("b"), 1)
        .await
        .unwrap()
        .is_empty());
}
