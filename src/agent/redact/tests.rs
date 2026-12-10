use super::*;

#[test]
fn takes_out_credentials_and_keeps_plain_headers() {
    let secrets = secrets([
        ("Authorization", "Bearer sk-abcdef123456"),
        ("x-api-key", "key-0987654321"),
        ("anthropic-version", "2023-06-01"),
        ("x-short", "abc"),
    ]);
    let text = "bad header Authorization: Bearer sk-abcdef123456, token sk-abcdef123456, \
                    key-0987654321, version 2023-06-01, abc";
    assert_eq!(
        redact(text, &secrets),
        "bad header Authorization: [redacted], token [redacted], [redacted], \
             version 2023-06-01, abc"
    );
}

#[test]
fn takes_out_a_forms_tokens_and_keeps_its_plain_fields() {
    let secrets = form_secrets(
        "grant_type=refresh_token&refresh_token=rt_abc%2Fdef123&client_id=app_0123456789",
    );
    assert_eq!(secrets, ["rt_abc/def123", "rt_abc%2Fdef123"]);
    assert_eq!(
        redact("invalid refresh_token: rt_abc/def123", &secrets),
        "invalid refresh_token: [redacted]"
    );
}

#[test]
fn a_value_with_spaces_after_a_word_that_is_no_scheme_stays_whole() {
    let secrets = secrets([("x-custom", "my-secret-1 and-more")]);
    assert_eq!(secrets, ["my-secret-1 and-more"]);
}
