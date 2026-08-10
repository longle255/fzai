use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use crate::generation::{GenerationRequest, GenerationResult, MAX_CANDIDATES};
use crate::provider::{CancellationToken, Provider, ProviderError, ProviderEvent};

const MAX_STREAMED_OUTPUT_BYTES: usize = 256 * 1024;

pub type RequestResult = Result<GenerationResult, ProviderError>;

enum WorkerEvent {
    Provider(ProviderEvent),
    Finished(RequestResult),
}

#[derive(Debug)]
pub enum RequestOutcome {
    Finished(RequestResult),
    Disconnected,
}

#[derive(Debug, Default)]
#[must_use]
pub struct RequestPoll {
    pub previews: Option<Vec<String>>,
    pub outcome: Option<RequestOutcome>,
}

pub struct RequestWorker {
    receiver: Receiver<WorkerEvent>,
    cancellation: CancellationToken,
    stream: PreviewStream,
}

impl RequestWorker {
    #[must_use]
    pub fn start(provider: &Arc<dyn Provider>, request: GenerationRequest) -> Self {
        let cancellation = CancellationToken::default();
        let worker_cancellation = cancellation.clone();
        let provider = Arc::clone(provider);
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let event_sender = sender.clone();
            let result = provider.generate(&request, &worker_cancellation, &move |event| {
                let _ = event_sender.send(WorkerEvent::Provider(event));
            });
            let _ = sender.send(WorkerEvent::Finished(result));
        });
        Self {
            receiver,
            cancellation,
            stream: PreviewStream::default(),
        }
    }

    pub fn poll(&mut self) -> RequestPoll {
        loop {
            match self.receiver.try_recv() {
                Ok(WorkerEvent::Provider(ProviderEvent::OutputTextDelta(delta))) => {
                    if self.stream.push(&delta) {
                        return RequestPoll {
                            previews: Some(self.stream.commands.clone()),
                            outcome: None,
                        };
                    }
                }
                Ok(WorkerEvent::Provider(_)) => {}
                Ok(WorkerEvent::Finished(result)) => {
                    return RequestPoll {
                        previews: None,
                        outcome: Some(RequestOutcome::Finished(result)),
                    };
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    return RequestPoll {
                        previews: None,
                        outcome: Some(RequestOutcome::Disconnected),
                    };
                }
            }
        }
        RequestPoll::default()
    }

    pub fn cancel(&self) {
        self.cancellation.cancel();
    }
}

impl Drop for RequestWorker {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Debug, Default)]
struct PreviewStream {
    output: String,
    commands: Vec<String>,
    limit_reached: bool,
}

impl PreviewStream {
    fn push(&mut self, delta: &str) -> bool {
        if self.limit_reached {
            return false;
        }
        if self.output.len().saturating_add(delta.len()) > MAX_STREAMED_OUTPUT_BYTES {
            self.limit_reached = true;
            return false;
        }
        self.output.push_str(delta);
        let commands = command_previews(&self.output);
        if commands == self.commands {
            return false;
        }
        self.commands = commands;
        true
    }
}

fn command_previews(output: &str) -> Vec<String> {
    let bytes = output.as_bytes();
    let mut commands = Vec::new();
    let mut index = 0;

    while index < bytes.len() && commands.len() < MAX_CANDIDATES {
        if bytes[index] != b'"' {
            index += 1;
            continue;
        }
        let (key, complete, next) = decode_json_string(bytes, index + 1);
        if !complete {
            break;
        }
        index = next;
        if key != "command" {
            continue;
        }
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index += 1;
        }
        if bytes.get(index) != Some(&b':') {
            continue;
        }
        index += 1;
        while bytes.get(index).is_some_and(u8::is_ascii_whitespace) {
            index += 1;
        }
        if bytes.get(index) != Some(&b'"') {
            continue;
        }
        let (command, complete, next) = decode_json_string(bytes, index + 1);
        if !command.is_empty() {
            commands.push(
                command
                    .chars()
                    .map(|character| {
                        if character.is_control() {
                            ' '
                        } else {
                            character
                        }
                    })
                    .collect(),
            );
        }
        index = next;
        if !complete {
            break;
        }
    }
    commands
}

fn decode_json_string(input: &[u8], mut index: usize) -> (String, bool, usize) {
    let mut decoded = String::new();
    while index < input.len() {
        match input[index] {
            b'"' => return (decoded, true, index + 1),
            b'\\' => {
                let Some(escape) = input.get(index + 1).copied() else {
                    break;
                };
                match escape {
                    b'"' => decoded.push('"'),
                    b'\\' => decoded.push('\\'),
                    b'/' => decoded.push('/'),
                    b'b' => decoded.push('\u{0008}'),
                    b'f' => decoded.push('\u{000c}'),
                    b'n' => decoded.push('\n'),
                    b'r' => decoded.push('\r'),
                    b't' => decoded.push('\t'),
                    b'u' => {
                        let Some(first) = decode_hex_quad(input, index + 2) else {
                            break;
                        };
                        if (0xd800..=0xdbff).contains(&first) {
                            if input.get(index + 6..index + 8) != Some(b"\\u") {
                                break;
                            }
                            let Some(second) = decode_hex_quad(input, index + 8) else {
                                break;
                            };
                            if !(0xdc00..=0xdfff).contains(&second) {
                                break;
                            }
                            let scalar = 0x1_0000
                                + ((u32::from(first) - 0xd800) << 10)
                                + (u32::from(second) - 0xdc00);
                            let Some(character) = char::from_u32(scalar) else {
                                break;
                            };
                            decoded.push(character);
                            index += 12;
                            continue;
                        }
                        let Some(character) = char::from_u32(u32::from(first)) else {
                            break;
                        };
                        decoded.push(character);
                        index += 6;
                        continue;
                    }
                    _ => break,
                }
                index += 2;
            }
            byte if byte < 0x20 => break,
            _ => {
                let Ok(value) = std::str::from_utf8(&input[index..]) else {
                    break;
                };
                let Some(character) = value.chars().next() else {
                    break;
                };
                decoded.push(character);
                index += character.len_utf8();
            }
        }
    }
    (decoded, false, input.len())
}

fn decode_hex_quad(input: &[u8], start: usize) -> Option<u16> {
    let digits = input.get(start..start + 4)?;
    let digits = std::str::from_utf8(digits).ok()?;
    u16::from_str_radix(digits, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generation::{GeneratedCandidate, ModelRiskHint, PlatformContext, TargetShell};
    use crate::provider::EventSink;

    struct StreamingFixture;

    struct CancellationFixture {
        stopped: mpsc::Sender<()>,
    }

    impl Provider for StreamingFixture {
        fn generate(
            &self,
            _request: &GenerationRequest,
            _cancellation: &CancellationToken,
            events: &dyn EventSink,
        ) -> RequestResult {
            events.emit(ProviderEvent::OutputTextDelta(
                r#"{"candidates":[{"command":"echo wor"#.into(),
            ));
            events.emit(ProviderEvent::OutputTextDelta(r#"ker"}"#.into()));
            Ok(GenerationResult {
                candidates: vec![GeneratedCandidate {
                    command: "echo worker".into(),
                    explanation: "Exercises the worker boundary.".into(),
                    assumptions: vec![],
                    model_risk_hint: ModelRiskHint::Low,
                }],
            })
        }
    }

    impl Provider for CancellationFixture {
        fn generate(
            &self,
            _request: &GenerationRequest,
            cancellation: &CancellationToken,
            _events: &dyn EventSink,
        ) -> RequestResult {
            while !cancellation.is_cancelled() {
                std::thread::yield_now();
            }
            let _ = self.stopped.send(());
            Err(ProviderError::Cancelled)
        }
    }

    fn request() -> GenerationRequest {
        GenerationRequest {
            prompt: "test request worker".into(),
            target_shell: TargetShell::Zsh,
            platform: PlatformContext {
                os: "test".into(),
                architecture: "test".into(),
                current_directory: "test".into(),
            },
            directory: None,
        }
    }

    #[test]
    fn fragmented_output_exposes_decoded_command_previews() {
        let mut stream = PreviewStream::default();

        assert!(stream.push(r#"{"candidates":[{"command":"printf \"hel"#));
        assert_eq!(stream.commands, &[r#"printf "hel"#]);

        assert!(stream.push(r#"lo\"\u0020world","explanation":"Prints"},{"command":"echo sec"#,));
        assert_eq!(stream.commands, &[r#"printf "hello" world"#, "echo sec"]);
    }

    #[test]
    fn incomplete_json_escape_is_withheld_until_decodable() {
        let mut stream = PreviewStream::default();
        assert!(stream.push(r#"{"candidates":[{"command":"echo \u26"#));
        assert_eq!(stream.commands, &["echo "]);

        assert!(stream.push("03\"}"));
        assert_eq!(stream.commands, &["echo ☃"]);
    }

    #[test]
    fn stream_limit_stops_additional_preview_buffering() {
        let mut stream = PreviewStream::default();
        assert!(!stream.push(&"x".repeat(MAX_STREAMED_OUTPUT_BYTES + 1)));
        assert!(stream.limit_reached);
        assert!(stream.output.is_empty());
        assert!(!stream.push(r#"{"command":"echo ignored"}"#));
    }

    #[test]
    fn worker_delivers_previews_and_typed_completion() {
        let provider: Arc<dyn Provider> = Arc::new(StreamingFixture);
        let mut worker = RequestWorker::start(&provider, request());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(1);
        let mut previews = None;

        loop {
            let poll = worker.poll();
            if poll.previews.is_some() {
                previews = poll.previews;
            }
            if let Some(outcome) = poll.outcome {
                assert_eq!(previews.as_deref(), Some(&["echo worker".into()][..]));
                let RequestOutcome::Finished(Ok(result)) = outcome else {
                    panic!("worker should finish successfully");
                };
                assert_eq!(result.candidates[0].command, "echo worker");
                break;
            }
            assert!(std::time::Instant::now() < deadline, "worker timed out");
            std::thread::yield_now();
        }
    }

    #[test]
    fn queued_completion_does_not_overtake_a_stream_preview() {
        let (sender, receiver) = mpsc::channel();
        sender
            .send(WorkerEvent::Provider(ProviderEvent::OutputTextDelta(
                r#"{"candidates":[{"command":"echo now"}]}"#.into(),
            )))
            .unwrap();
        sender
            .send(WorkerEvent::Finished(Ok(GenerationResult {
                candidates: vec![GeneratedCandidate {
                    command: "echo now".into(),
                    explanation: "Exercises preview ordering.".into(),
                    assumptions: vec![],
                    model_risk_hint: ModelRiskHint::Low,
                }],
            })))
            .unwrap();

        let mut worker = RequestWorker {
            receiver,
            cancellation: CancellationToken::default(),
            stream: PreviewStream::default(),
        };

        let preview = worker.poll();
        assert_eq!(preview.previews.as_deref(), Some(&["echo now".into()][..]));
        assert!(preview.outcome.is_none());

        let completion = worker.poll();
        assert!(completion.previews.is_none());
        assert!(matches!(
            completion.outcome,
            Some(RequestOutcome::Finished(Ok(_)))
        ));
    }

    #[test]
    fn dropping_worker_cancels_the_provider_request() {
        let (stopped_sender, stopped_receiver) = mpsc::channel();
        let provider: Arc<dyn Provider> = Arc::new(CancellationFixture {
            stopped: stopped_sender,
        });

        let worker = RequestWorker::start(&provider, request());
        drop(worker);

        stopped_receiver
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("provider should observe cancellation");
    }
}
