use super::ResponseAccumulator;
use std::io;

#[test]
fn skips_blank_lines() {
    let mut seen = Vec::new();
    let mut acc = ResponseAccumulator::default();
    let mut cb = |tok: &str| {
        seen.push(tok.to_string());
        Ok(())
    };

    let done = acc
        .process_line("   \r\n", &mut cb)
        .expect("valid blank line");
    assert!(!done);
    assert_eq!(seen, [] as [String; 0]);
    assert_eq!(acc.content, "");
    assert!(acc.tool_calls.is_empty());
}

#[test]
fn accumulates_tokens_until_done() {
    let mut seen = Vec::new();
    let mut acc = ResponseAccumulator::default();
    let mut cb = |tok: &str| {
        seen.push(tok.to_string());
        Ok(())
    };

    let done_first = acc
        .process_line(
            r#"{"message":{"role":"assistant","content":"Hel"},"done":false}"#,
            &mut cb,
        )
        .expect("first chunk");
    assert!(!done_first);

    let done_second = acc
        .process_line(
            r#"{"message":{"role":"assistant","content":"lo!"},"done":false}"#,
            &mut cb,
        )
        .expect("second chunk");
    assert!(!done_second);

    let done_final = acc
        .process_line(
            r#"{"message":{"role":"assistant","content":""},"done":true}"#,
            &mut cb,
        )
        .expect("final chunk");
    assert!(done_final);

    let message = acc.into_message();
    assert_eq!(message.role, "assistant");
    assert_eq!(message.content, "Hello!");
    assert!(message.tool_calls.is_none());
    assert!(message.tool_name.is_none());
    assert_eq!(seen, vec!["Hel", "lo!"]);
}

#[test]
fn accumulates_tool_calls() {
    let mut acc = ResponseAccumulator::default();
    let mut cb = |_: &str| Ok(());

    let done = acc
        .process_line(
            r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"current_time","arguments":{}}}]},"done":false}"#,
            &mut cb,
        )
        .expect("tool call chunk");

    assert!(!done);
    assert_eq!(acc.tool_calls.len(), 1);
    assert_eq!(acc.tool_calls[0].function.name, "current_time");

    let message = acc.into_message();
    assert_eq!(message.tool_calls.as_ref().map(Vec::len), Some(1));
}

#[test]
fn handles_missing_message_field() {
    let mut acc = ResponseAccumulator::default();
    let mut cb = |_: &str| Ok(());

    let done = acc
        .process_line(r#"{"done":true}"#, &mut cb)
        .expect("chunk without message");
    assert!(done);

    let message = acc.into_message();
    assert_eq!(message.content, "");
    assert!(message.tool_calls.is_none());
}

#[test]
fn rejects_invalid_json() {
    let mut acc = ResponseAccumulator::default();
    let mut cb = |_: &str| Ok(());

    let err = acc.process_line("{not valid json", &mut cb);
    assert!(err.is_err());
}

#[test]
fn propagates_callback_io_error() {
    let mut acc = ResponseAccumulator::default();
    let mut cb = |_: &str| Err(io::Error::new(io::ErrorKind::BrokenPipe, "stdout closed"));

    let err = acc
        .process_line(
            r#"{"message":{"role":"assistant","content":"hi"},"done":false}"#,
            &mut cb,
        )
        .expect_err("expected io error");

    let io_err = err.downcast_ref::<io::Error>().expect("io::Error source");
    assert_eq!(io_err.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(acc.content, "");
}
