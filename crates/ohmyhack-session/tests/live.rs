use ohmyhack_core::message::MessageRole;
use ohmyhack_session::live::{LiveConversation, LiveDestination, LiveError};

const URL: &str = "https://example.com/v1/chat/completions";

fn destination() -> LiveDestination {
    LiveDestination::new("example", URL, "first-model").unwrap()
}

#[test]
fn replay_preserves_text_and_roles() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat.json");
    let dest = destination();
    let mut chat = LiveConversation::open(&path, &dest).unwrap();
    assert_eq!(chat.messages(&dest, "first").unwrap().len(), 1);
    assert!(!path.exists());
    chat.record(&dest, "first", "reply").unwrap();
    let chat = LiveConversation::open(&path, &dest).unwrap();
    let messages = chat.messages(&dest, "next").unwrap();
    assert_eq!(
        messages.iter().map(|m| m.text()).collect::<Vec<_>>(),
        ["first", "reply", "next"]
    );
    assert_eq!(
        messages.iter().map(|m| m.role).collect::<Vec<_>>(),
        [MessageRole::User, MessageRole::Assistant, MessageRole::User]
    );
}

#[test]
fn no_replay_or_write_when_any_destination_field_changes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat.json");
    let dest = destination();
    let mut chat = LiveConversation::open(&path, &dest).unwrap();
    chat.record(&dest, "private", "response").unwrap();
    for changed in [
        LiveDestination::new("other", URL, "first-model").unwrap(),
        LiveDestination::new("example", "https://example.com/other", "first-model").unwrap(),
        LiveDestination::new("example", URL, "other-model").unwrap(),
    ] {
        assert!(matches!(
            LiveConversation::open(&path, &changed),
            Err(LiveError::DestinationMismatch)
        ));
        assert!(matches!(
            chat.messages(&changed, "next"),
            Err(LiveError::DestinationMismatch)
        ));
        assert!(matches!(
            chat.record(&changed, "next", "answer"),
            Err(LiveError::DestinationMismatch)
        ));
    }
    assert_eq!(chat.messages(&dest, "next").unwrap().len(), 3);
}

#[test]
fn bounds_keep_the_newest_complete_turns() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat.json");
    let dest = destination();
    let mut chat = LiveConversation::open(&path, &dest).unwrap();
    for i in 0..20 {
        chat.record(&dest, &i.to_string(), "reply").unwrap();
    }
    let history = chat.messages(&dest, "next").unwrap();
    assert_eq!(history.len(), 33);
    assert_eq!(history[0].text(), "4");
    let max = "é".repeat(4096);
    for _ in 0..3 {
        chat.record(&dest, &max, &max).unwrap();
    }
    let chat = LiveConversation::open(&path, &dest).unwrap();
    let messages = chat.messages(&dest, &max).unwrap();
    assert_eq!(messages.len(), 3);
    assert!(matches!(
        chat.messages(&dest, &(max + "!")),
        Err(LiveError::MessageTooLarge)
    ));
}

#[test]
fn stale_snapshot_does_not_overwrite_a_new_turn() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat.json");
    let dest = destination();
    let mut first = LiveConversation::open(&path, &dest).unwrap();
    let mut stale = LiveConversation::open(&path, &dest).unwrap();
    first.record(&dest, "keep", "reply").unwrap();
    assert!(matches!(
        stale.record(&dest, "replace", "reply"),
        Err(LiveError::HistoryChanged)
    ));
    assert_eq!(
        LiveConversation::open(&path, &dest)
            .unwrap()
            .messages(&dest, "next")
            .unwrap()[0]
            .text(),
        "keep"
    );
}

#[cfg(unix)]
#[test]
fn private_files_only_and_invalid_files_are_not_overwritten() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chat.json");
    let dest = destination();
    let mut chat = LiveConversation::open(&path, &dest).unwrap();
    chat.record(&dest, "hello", "hi").unwrap();
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o077,
        0
    );
    let link = dir.path().join("link.json");
    symlink(&path, &link).unwrap();
    assert!(matches!(
        LiveConversation::open(&link, &dest),
        Err(LiveError::InvalidHistory)
    ));
    std::fs::write(&path, "broken JSON").unwrap();
    assert!(matches!(
        chat.record(&dest, "new", "answer"),
        Err(LiveError::InvalidHistory)
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "broken JSON");
}
