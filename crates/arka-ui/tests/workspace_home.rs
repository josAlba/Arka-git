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

#[test]
fn github_photos_only_use_valid_logins() {
    use arka_ui::gravatar::profile_images;
    let photos = |user| profile_images("https://github.com/team/pr", user, None, None);
    assert!(photos("../other?token").is_empty());
    assert!(photos("").is_empty());
    assert_eq!(
        photos("ana-e2e"),
        ["https://avatars.githubusercontent.com/ana-e2e?s=80"]
    );
}

#[test]
fn profiles_never_cross_providers_and_fall_back_to_gravatar() {
    use arka_ui::gravatar::{gravatar_url, profile_images};
    for url in [
        "https://gitlab.com/group/p",
        "https://bitbucket.org/team/p",
        "https://github.com.invalid/p",
    ] {
        let images = profile_images(url, "ana", None, Some("ana@example.org"));
        assert_eq!(images, vec![gravatar_url("ana@example.org", 80).unwrap()]);
    }
    let photo = "https://gitlab.com/uploads/-/system/user/avatar/1/a.jpg";
    assert_eq!(
        profile_images(
            "https://gitlab.com/g/p",
            "ana",
            Some(photo),
            Some("ana@example.org")
        ),
        vec![
            photo.to_owned(),
            gravatar_url("ana@example.org", 80).unwrap()
        ]
    );
    assert!(
        profile_images(
            "https://gitlab.com/g/p",
            "ana",
            Some("https://example.com/p"),
            None
        )
        .is_empty()
    );
}
