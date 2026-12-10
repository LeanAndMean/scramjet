use super::*;

#[test]
fn a_standard_body_shows_its_message_and_type() {
    let anthropic = "provider: anthropic/claude-haiku-5-5: HTTP 529 <unknown status code>: \
            {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"Overloaded\"}} \
            (after 3 retries)";
    assert_eq!(
        readable(anthropic),
        "provider: anthropic/claude-haiku-5-5: HTTP 529 <unknown status code>: Overloaded \
             (overloaded_error) (after 3 retries)"
    );
    let openai = "HTTP 400 Bad Request: {\n  \"error\": {\n    \"message\": \"Unsupported \
            parameter: 'temperature'.\",\n    \"type\": \"invalid_request_error\",\n    \
            \"param\": null,\n    \"code\": \"unsupported_parameter\"\n  }\n}";
    assert_eq!(
        readable(openai),
        "HTTP 400 Bad Request: Unsupported parameter: 'temperature'. \
             (invalid_request_error, unsupported_parameter)"
    );
    // As a local proxy answered a model it does not serve, its type its code.
    let proxy = "HTTP 503 Service Unavailable: {\"error\":{\"message\":\"m is not \
            available.\\n\\nSwitch models.\",\"type\":\"model_unavailable\",\"code\":\
            \"model_unavailable\"}}";
    assert_eq!(
        readable(proxy),
        "HTTP 503 Service Unavailable: m is not available.\n\nSwitch models. \
             (model_unavailable)"
    );
}

#[test]
fn what_is_not_recognized_stays_as_json() {
    let google = "HTTP 429 Too Many Requests: {\"error\":{\"code\":429,\"message\":\
            \"Quota exceeded.\",\"status\":\"RESOURCE_EXHAUSTED\",\"details\":[{\"a\":1}]}}";
    assert_eq!(
        readable(google),
        "HTTP 429 Too Many Requests: Quota exceeded. (RESOURCE_EXHAUSTED) \
             {\"error\":{\"details\":[{\"a\":1}]}}"
    );
    let anthropic = "HTTP 400 Bad Request: {\"type\":\"error\",\"error\":{\"type\":\
            \"invalid_request_error\",\"message\":\"bad\"},\"request_id\":\"req_1\"}";
    assert_eq!(
        readable(anthropic),
        "HTTP 400 Bad Request: bad (invalid_request_error) {\"request_id\":\"req_1\"}"
    );
    let code = "HTTP 400 Bad Request: {\"error\":{\"message\":\"no\",\"code\":7}}";
    assert_eq!(
        readable(code),
        "HTTP 400 Bad Request: no {\"error\":{\"code\":7}}"
    );
}

#[test]
fn other_bodies_stay_as_they_came() {
    for text in [
        "HTTP 400 Bad Request: invalid request",
        "HTTP 400 Bad Request: {\"error\":\"invalid_grant\"}",
        "HTTP 400 Bad Request: {\"error\":{\"message\":\"\",\"type\":\"x\"}}",
        "HTTP 400 Bad Request: {\"error\":{\"message\":\"cut",
        "HTTP 500 Internal Server Error: [{\"error\":{\"message\":\"no\"}}]",
        "tool: {\"error\":{\"message\":\"no\"}}",
        "cannot connect: {",
    ] {
        assert!(matches!(readable(text), Cow::Borrowed(_)), "{text}");
    }
}
