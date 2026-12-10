use super::*;

#[test]
fn invalid_questions_get_scramjets_errors() {
    let error = |arguments: Value| Question::parse(&arguments).unwrap_err();
    assert_eq!(
        error(json!({"type":"choose","message":"Which?"})),
        "Unknown interaction type: choose"
    );
    assert_eq!(
        error(json!({"type":"confirm","message":"  "})),
        "Validation error: 'message' is required and must be non-empty."
    );
    assert_eq!(
        error(json!({"type":"select","message":"Which?","options":[]})),
        "Validation error: 'options' is required and must be a non-empty array for select type."
    );
    assert_eq!(
        error(json!({"type":"select","message":"Which?",
            "options":[{"value":"a","label":"A"},{"value":"b","label":" "}]})),
        "Validation error: 'options[1]' must include non-empty string 'value' and 'label'."
    );
    assert_eq!(
        error(json!({"type":"select","message":"Which?","recommended":2,
            "options":[{"value":"a","label":"A"},{"value":"b","label":"B"}]})),
        "Validation error: 'recommended' index 2 is out of range (0-1)."
    );
    // Options are only read for a select question.
    let freetext = json!({"type":"freetext","message":"Why?","options":[]});
    assert!(Question::parse(&freetext).is_ok());
}

#[test]
fn answers_are_scramjets_and_shown_with_the_question() {
    let select = json!({"type":"select","message":"Which **one**?","recommended":1,
        "options":[{"value":"a","label":"Alpha","description":"first"},{"value":"b","label":"Beta"}]});
    let question = Question::parse(&select).unwrap();
    assert_eq!(question.recommended, Some(1));
    let (chosen, ends) = question.answer(Some(&Reply::Chosen(1)), false);
    assert_eq!((chosen.as_str(), ends), (r#"{"selected":"b"}"#, false));
    assert_eq!(
        shown(&select, &chosen).unwrap(),
        ("Which **one**?".into(), "  Alpha — first\n→ Beta".into())
    );
    let (cancelled, ends) = question.answer(None, false);
    assert_eq!((cancelled.as_str(), ends), (r#"{"cancelled":true}"#, true));
    assert_eq!(
        shown(&select, &cancelled).unwrap().1,
        "Options:\n- Alpha — first\n- Beta\nCancelled"
    );
    let typed = Reply::Typed("Gamma, \"the third\"".into());
    let (answer, ends) = question.answer(Some(&typed), false);
    assert_eq!(answer, r#"{"typed":"Gamma, \"the third\""}"#);
    assert!(!ends);
    assert_eq!(
        shown(&select, &answer).unwrap().1,
        "  Alpha — first\n  Beta\nAnswer: Gamma, \"the third\""
    );

    let confirm = json!({"type":"confirm","message":"Go?"});
    let question = Question::parse(&confirm).unwrap();
    assert_eq!(question.options.len(), 2);
    for (chosen, sent, text) in [
        (
            Some(Reply::Chosen(0)),
            r#"{"confirmed":true}"#,
            "Answer: Yes",
        ),
        (
            Some(Reply::Chosen(1)),
            r#"{"confirmed":false}"#,
            "Answer: No",
        ),
        (
            Some(Reply::Typed("Later".into())),
            r#"{"typed":"Later"}"#,
            "Answer: Later",
        ),
        (None, r#"{"cancelled":true}"#, "Cancelled"),
    ] {
        let (answer, ends) = question.answer(chosen.as_ref(), false);
        assert_eq!((answer.as_str(), ends), (sent, chosen.is_none()));
        assert_eq!(shown(&confirm, &answer).unwrap().1, text);
    }

    let freetext = json!({"type":"freetext","message":"Why?"});
    let (reply, ends) = Question::parse(&freetext).unwrap().answer(None, false);
    assert_eq!((reply.as_str(), ends), (r#"{"parked":false}"#, true));
    assert_eq!(shown(&freetext, &reply).unwrap().1, "Reply at the prompt");
    let (parked, _) = Question::parse(&freetext).unwrap().answer(None, true);
    assert_eq!(
        shown(&freetext, &parked).unwrap().1,
        "Waiting for your reply"
    );
    // An error result is shown as it is.
    assert_eq!(shown(&json!({"type":"confirm"}), "Validation error"), None);
    assert_eq!(shown(&confirm, "UI interaction failed"), None);
}
