use chrono::{Duration, Utc};
use investment_app::auth::{
    can_access, hash_password, hash_token, invitation_valid, new_token, verify_password, Role,
    User,
};

#[test]
fn password_hash_roundtrip() {
    let hash = hash_password("correct horse battery staple").unwrap();
    assert!(verify_password("correct horse battery staple", &hash));
    assert!(!verify_password("wrong password", &hash));
    assert!(!hash.contains("correct horse"));
}

#[test]
fn token_hash_is_not_token() {
    let token = new_token();
    assert_eq!(token.len(), 64);
    assert_ne!(hash_token(&token), token);
    assert_eq!(hash_token(&token), hash_token(&token));
}

#[test]
fn invitation_expiry_and_single_use() {
    let now = Utc::now();
    assert!(invitation_valid(now + Duration::days(1), None, now));
    assert!(!invitation_valid(now - Duration::days(1), None, now));
    assert!(!invitation_valid(
        now + Duration::days(1),
        Some(now),
        now
    ));
}

#[test]
fn admin_cannot_access_other_users_data() {
    let admin = User {
        id: 1,
        email: "a@example.com".to_string(),
        display_name: "admin".to_string(),
        role: Role::Admin,
    };
    assert!(can_access(1, &admin));
    assert!(!can_access(2, &admin));
}
