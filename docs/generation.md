# Provider and generation behavior

The launch provider uses `POST /v1/responses` at the official OpenAI endpoint by
default. When `OPENAI_BASE_URL` is set, fzai instead posts to `/responses` below
that base URL. Requests use `store: false` and strict Structured Outputs through
`text.format`. The schema accepts one to four candidates and applies byte, item,
assumption, and control-character limits again after decoding.

Requests set `stream: true` and consume Responses API server-sent events.
`response.output_text.delta` text is decoded incrementally so the picker can
show command drafts while generation is still in progress. Drafts are display
only: they cannot be selected, inserted, or executed. The completed output must
still pass local schema validation, target-shell parse-only validation, and
deterministic risk rules before it becomes actionable.

Requests carry a shell-specific system instruction that treats prompts and
filenames as untrusted data.

Authentication, rate-limit, timeout, offline, malformed-output, and general API
errors have distinct user-facing messages. Contract tests use a sanitized local
HTTP fixture. Run the opt-in billable smoke test with:

```sh
cargo test live_smoke_test -- --ignored --exact
```

The stream parser requires an explicit `response.completed` event, bounds both
individual event and aggregate output size, and maps failed, incomplete, and
error events to provider failures. JSON escapes split across deltas are withheld
from the draft until they can be decoded safely.
