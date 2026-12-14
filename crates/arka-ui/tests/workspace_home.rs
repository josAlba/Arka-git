const HOME: &str = include_str!("../src/screens/home.rs");

#[test]
fn workspace_does_not_query_project_memory() {
    assert!(!HOME.contains("MemoryStatus"));
    assert!(!HOME.contains("dash-memory"));
}

#[test]
fn resume_uses_real_history_and_both_inboxes_are_searchable() {
    assert!(HOME.contains("VcHistory {"));
    assert_eq!(HOME.matches("<InboxSearch ").count(), 2);
    assert!(
        HOME.find("class=\"home-add\"").unwrap() < HOME.find("class=\"home-nav-list\"").unwrap()
    );
}
