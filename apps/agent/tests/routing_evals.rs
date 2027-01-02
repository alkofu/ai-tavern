use ai_tavern::agent::skills::SKILLS;
use ai_tavern::agent::tools::{TOOLS, ToolEvent};
use ai_tavern::agent::{Agent, TurnTrace};
use ai_tavern::args::Cli;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

#[derive(Debug, Deserialize)]
struct RoutingCase {
    id: String,
    prompt: String,
    #[serde(default)]
    required_tools: Vec<String>,
    #[serde(default)]
    expected_skills: Vec<String>,
    #[serde(default)]
    forbidden_tools: Vec<String>,
    #[serde(default)]
    ordered_pairs: Vec<[String; 2]>,
    max_steps: usize,
}

fn grade_routing(case: &RoutingCase, calls: &[ToolEvent], steps: usize) -> Vec<String> {
    let mut failures = Vec::new();
    let names: Vec<&str> = calls.iter().map(|c| c.name.as_str()).collect();

    for req in &case.required_tools {
        if !names.contains(&req.as_str()) {
            failures.push(format!("missing required tool `{req}` (got {names:?})"));
        }
    }

    for skill in &case.expected_skills {
        let loaded = calls.iter().any(|c| {
            c.name == "load_skill"
                && c.args.get("name").and_then(Value::as_str) == Some(skill.as_str())
        });
        if !loaded {
            failures.push(format!("missing expected skill `{skill}`"));
        }
    }

    for bad in &case.forbidden_tools {
        if names.contains(&bad.as_str()) {
            failures.push(format!("called forbidden tool `{bad}`"));
        }
    }

    for [first, second] in &case.ordered_pairs {
        let first_idx = names.iter().position(|n| n == first);
        let second_idx = names.iter().position(|n| n == second);
        if let (Some(a), Some(b)) = (first_idx, second_idx)
            && a >= b
        {
            failures.push(format!(
                "expected `{first}` before `{second}` (got {names:?})"
            ));
        }
    }

    if steps > case.max_steps {
        failures.push(format!("exceeded max_steps ({steps} > {})", case.max_steps));
    }

    failures
}

fn load_cases(path: &str) -> Vec<RoutingCase> {
    fs::read_to_string(path)
        .expect("read routing jsonl")
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("parse routing case"))
        .collect()
}

fn find_case<'a>(cases: &'a [RoutingCase], id: &str) -> &'a RoutingCase {
    cases
        .iter()
        .find(|case| case.id == id)
        .unwrap_or_else(|| panic!("missing eval case `{id}`"))
}

fn summarize_reply(reply: &str, max_chars: usize) -> String {
    let collapsed = reply.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let snippet: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{snippet}...")
    } else {
        snippet
    }
}

fn read_http_json_body(stream: &mut impl Read) -> Value {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        let n = stream.read(&mut chunk).expect("read request headers");
        assert!(n > 0, "unexpected EOF before end of HTTP headers");
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };

    let headers = std::str::from_utf8(&buf[..header_end]).expect("utf8 headers");
    let content_length = headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().expect("valid content-length"))
        })
        .expect("expected Content-Length header on POST /api/chat");

    let mut body = buf[header_end..].to_vec();
    while body.len() < content_length {
        let n = stream.read(&mut chunk).expect("read request body");
        assert!(n > 0, "unexpected EOF while reading HTTP body");
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(content_length);

    serde_json::from_slice(&body).expect("parse request JSON")
}

fn spawn_mock_ollama(responses: Vec<Value>) -> (String, thread::JoinHandle<Vec<Value>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock ollama");
    let addr = listener.local_addr().expect("mock local addr");
    let base_url = format!("http://{addr}");

    let handle = thread::spawn(move || {
        let mut captured = Vec::with_capacity(responses.len());
        for message in responses {
            let (mut stream, _) = listener.accept().expect("accept request");
            let req_body = read_http_json_body(&mut stream);
            captured.push(req_body);

            let line = format!(
                "{}\n",
                serde_json::to_string(&json!({
                    "message": message,
                    "done": true
                }))
                .expect("serialize mock chunk")
            );
            let http_response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{line}",
                line.len()
            );
            stream
                .write_all(http_response.as_bytes())
                .expect("write mock response");
            stream.flush().expect("flush mock response");
        }
        captured
    });

    (base_url, handle)
}

fn eval_cli() -> Cli {
    let ollama_base_url =
        std::env::var("OLLAMA_BASE_URL").unwrap_or_else(|_| "http://127.0.0.1:11434".to_string());
    let ollama_model =
        std::env::var("OLLAMA_MODEL").expect("set OLLAMA_MODEL to run live routing evals");

    assert!(
        !ollama_base_url.trim().is_empty(),
        "OLLAMA_BASE_URL cannot be empty"
    );
    assert!(
        !ollama_model.trim().is_empty(),
        "OLLAMA_MODEL cannot be empty"
    );

    Cli {
        ollama_base_url: ollama_base_url.trim().to_string(),
        ollama_model: ollama_model.trim().to_string(),
        serve_only: false,
    }
}

async fn run_agent_once(cli: &Cli, prompt: &str) -> TurnTrace {
    let mut agent = Agent::new(cli).expect("create agent for eval");
    agent
        .ask_with_trace(prompt, |_| Ok(()))
        .await
        .expect("agent turn succeeded")
}

#[test]
fn eval_suite_jsonl_is_valid() {
    let cases = load_cases("evals/routing.jsonl");
    assert!(!cases.is_empty(), "routing eval suite should not be empty");

    let registered_tools: HashSet<&str> = TOOLS.iter().map(|tool| tool.name).collect();
    let registered_skills: HashSet<&str> = SKILLS.iter().map(|skill| skill.name).collect();
    let mut seen_ids = HashSet::new();

    for case in &cases {
        assert!(!case.id.trim().is_empty(), "case id must not be empty");
        assert!(
            seen_ids.insert(case.id.as_str()),
            "duplicate case id `{}`",
            case.id
        );
        assert!(
            !case.prompt.trim().is_empty(),
            "case `{}` prompt must not be empty",
            case.id
        );
        assert!(
            case.max_steps >= 1,
            "case `{}` max_steps must be >= 1",
            case.id
        );

        let required: HashSet<&str> = case.required_tools.iter().map(String::as_str).collect();
        let forbidden: HashSet<&str> = case.forbidden_tools.iter().map(String::as_str).collect();

        for tool in required.iter().chain(forbidden.iter()) {
            assert!(
                registered_tools.contains(tool),
                "case `{}` references unknown tool `{tool}`",
                case.id
            );
        }
        assert!(
            required.is_disjoint(&forbidden),
            "case `{}` has overlapping required and forbidden tools",
            case.id
        );

        for skill in &case.expected_skills {
            assert!(
                registered_skills.contains(skill.as_str()),
                "case `{}` references unknown skill `{skill}`",
                case.id
            );
        }
        if !case.expected_skills.is_empty() {
            assert!(
                required.contains("load_skill"),
                "case `{}` expects skills so must require `load_skill`",
                case.id
            );
            assert!(
                !forbidden.contains("load_skill"),
                "case `{}` expects skills so must not forbid `load_skill`",
                case.id
            );
        }

        for [first, second] in &case.ordered_pairs {
            assert!(
                required.contains(first.as_str()) && required.contains(second.as_str()),
                "case `{}` ordered pair [{first}, {second}] must be in required_tools",
                case.id
            );
        }
    }
}

#[test]
fn grader_catches_wrong_skill_and_order() {
    let case = RoutingCase {
        id: "unit".into(),
        prompt: String::new(),
        required_tools: vec!["load_skill".into(), "get_current_time".into()],
        expected_skills: vec!["time-in-timezones".into()],
        forbidden_tools: vec!["shell".into()],
        ordered_pairs: vec![["load_skill".into(), "get_current_time".into()]],
        max_steps: 3,
    };

    let bad_trace = vec![
        ToolEvent {
            name: "get_current_time".into(),
            args: json!({}),
        },
        ToolEvent {
            name: "load_skill".into(),
            args: json!({ "name": "wrong-skill" }),
        },
    ];

    let errors = grade_routing(&case, &bad_trace, 2);
    assert_eq!(errors.len(), 2);
}

#[test]
fn grader_accepts_valid_skill_then_tool_trace() {
    let cases = load_cases("evals/routing.jsonl");
    let case = find_case(&cases, "skill-then-tool");

    let trace = vec![
        ToolEvent {
            name: "load_skill".into(),
            args: json!({ "name": "time-in-timezones" }),
        },
        ToolEvent {
            name: "get_current_time".into(),
            args: json!({}),
        },
    ];

    let errors = grade_routing(case, &trace, 3);
    assert!(errors.is_empty(), "expected no errors, got {errors:?}");
}

#[test]
fn grader_catches_forbidden_tool_missing_tool_and_step_limit() {
    let case = RoutingCase {
        id: "limits".into(),
        prompt: String::new(),
        required_tools: vec!["get_current_time".into()],
        expected_skills: vec![],
        forbidden_tools: vec!["load_skill".into()],
        ordered_pairs: vec![],
        max_steps: 2,
    };

    let trace = vec![ToolEvent {
        name: "load_skill".into(),
        args: json!({ "name": "time-in-timezones" }),
    }];

    let errors = grade_routing(&case, &trace, 3);
    assert_eq!(errors.len(), 3, "got {errors:?}");
}

#[tokio::test]
async fn agent_trace_records_direct_reply() {
    let cases = load_cases("evals/routing.jsonl");
    let case = find_case(&cases, "direct-no-tool");

    let (base_url, handle) = spawn_mock_ollama(vec![json!({
        "role": "assistant",
        "content": "Lifetime elision applies three rules."
    })]);
    let cli = Cli {
        ollama_base_url: base_url,
        ollama_model: "mock-model".to_string(),
        serve_only: false,
    };

    let trace = run_agent_once(&cli, &case.prompt).await;
    let requests = handle.join().expect("mock server thread");

    assert_eq!(requests.len(), 1);
    assert_eq!(trace.steps, 1);
    assert_eq!(trace.tool_calls, [] as [ToolEvent; 0]);
    assert_eq!(trace.reply, "Lifetime elision applies three rules.");
    assert_eq!(
        grade_routing(case, &trace.tool_calls, trace.steps),
        [] as [String; 0]
    );

    let tool_names: Vec<&str> = requests[0]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|tool| tool.pointer("/function/name").and_then(Value::as_str))
        .collect();
    assert!(tool_names.contains(&"get_current_time"));
    assert!(tool_names.contains(&"load_skill"));

    let system_content = requests[0]["messages"][0]["content"]
        .as_str()
        .expect("system prompt content");
    assert!(system_content.contains("time-in-timezones"));
}

#[tokio::test]
async fn agent_trace_records_skill_then_tool_and_injects_tool_outputs() {
    let cases = load_cases("evals/routing.jsonl");
    let case = find_case(&cases, "skill-then-tool");

    let (base_url, handle) = spawn_mock_ollama(vec![
        json!({
            "role": "assistant",
            "content": "",
            "tool_calls": [{
                "function": {
                    "name": "load_skill",
                    "arguments": { "name": "time-in-timezones" }
                }
            }]
        }),
        json!({
            "role": "assistant",
            "content": "",
            "tool_calls": [{
                "function": {
                    "name": "get_current_time",
                    "arguments": {}
                }
            }]
        }),
        json!({
            "role": "assistant",
            "content": "[TZ-MATH]\nDone."
        }),
    ]);
    let cli = Cli {
        ollama_base_url: base_url,
        ollama_model: "mock-model".to_string(),
        serve_only: false,
    };

    let trace = run_agent_once(&cli, &case.prompt).await;
    let requests = handle.join().expect("mock server thread");

    assert_eq!(requests.len(), 3);
    assert_eq!(trace.steps, 3);
    assert_eq!(
        trace.tool_calls,
        vec![
            ToolEvent {
                name: "load_skill".into(),
                args: json!({ "name": "time-in-timezones" }),
            },
            ToolEvent {
                name: "get_current_time".into(),
                args: json!({}),
            },
        ]
    );
    assert_eq!(trace.reply, "[TZ-MATH]\nDone.");
    let failures = grade_routing(case, &trace.tool_calls, trace.steps);
    assert!(failures.is_empty(), "unexpected failures: {failures:?}");

    let round2_tool_msg = requests[1]["messages"]
        .as_array()
        .expect("round 2 messages")
        .last()
        .expect("tool message after load_skill");
    assert_eq!(round2_tool_msg["role"], json!("tool"));
    assert_eq!(round2_tool_msg["tool_name"], json!("load_skill"));
    let skill_payload: Value =
        serde_json::from_str(round2_tool_msg["content"].as_str().expect("tool content"))
            .expect("valid skill json");
    assert_eq!(skill_payload["skill"], json!("time-in-timezones"));
    assert!(
        skill_payload["instructions"]
            .as_str()
            .expect("instructions")
            .contains("[TZ-MATH]")
    );

    let round3_tool_msg = requests[2]["messages"]
        .as_array()
        .expect("round 3 messages")
        .last()
        .expect("tool message after get_current_time");
    assert_eq!(round3_tool_msg["role"], json!("tool"));
    assert_eq!(round3_tool_msg["tool_name"], json!("get_current_time"));
    let time_payload: Value =
        serde_json::from_str(round3_tool_msg["content"].as_str().expect("tool content"))
            .expect("valid time json");
    assert!(time_payload.get("unix_seconds").is_some());
}

#[tokio::test]
#[ignore = "calls live model backend; run manually with OLLAMA_MODEL set"]
async fn live_routing_suite() {
    let cli = eval_cli();
    let cases = load_cases("evals/routing.jsonl");
    let trials: usize = std::env::var("EVAL_TRIALS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3);
    let filter = std::env::var("EVAL_CASE").ok();

    let mut consistent_passes = 0usize;
    let mut total_cases = 0usize;
    let mut report = Vec::new();

    for case in cases
        .iter()
        .filter(|c| filter.as_deref().is_none_or(|f| c.id.contains(f)))
    {
        total_cases += 1;
        let mut passed_trials = 0usize;

        for trial in 0..trials {
            let trace = run_agent_once(&cli, &case.prompt).await;
            let failures = grade_routing(case, &trace.tool_calls, trace.steps);
            if failures.is_empty() {
                passed_trials += 1;
            } else {
                let extra = if trace.tool_calls.is_empty() {
                    let snippet = summarize_reply(&trace.reply, 120);
                    format!(" (reply: {snippet:?})")
                } else {
                    String::new()
                };
                report.push(format!(
                    "[FAIL] {} trial {}/{}: {}{extra}",
                    case.id,
                    trial + 1,
                    trials,
                    failures.join("; ")
                ));
            }
        }

        eprintln!("[CASE] {}: {passed_trials}/{trials}", case.id);
        if passed_trials == trials {
            consistent_passes += 1;
        }
    }

    for line in &report {
        eprintln!("{line}");
    }
    eprintln!("pass^{trials}: {consistent_passes}/{total_cases}");
    assert!(
        report.is_empty(),
        "routing regressions detected ({} failed trial(s))",
        report.len()
    );
}
