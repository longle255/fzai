# Provider and generation behavior

The launch provider uses `POST /v1/responses` at the official OpenAI endpoint by
default. When `OPENAI_BASE_URL` is set, fzai instead posts to `/responses` below
that base URL. Requests use `store: false` and strict Structured Outputs through
`text.format`. The schema accepts one to four candidates and applies byte, item,
assumption, and control-character limits again after decoding.

Requests carry a shell-specific system instruction that treats prompts and
filenames as untrusted data. Provider output then passes through local schema
validation, target-shell parse-only validation, and deterministic risk rules.

Authentication, rate-limit, timeout, offline, malformed-output, and general API
errors have distinct user-facing messages. Contract tests use a sanitized local
HTTP fixture. Run the opt-in billable smoke test with:

```sh
cargo test live_smoke_test -- --ignored --exact
```

## Streaming decision

V1 does not stream. Strict JSON candidates are useful only after a complete
schema-valid object is available, while incremental JSON parsing adds partial
state, cancellation, and malformed-fragment complexity without improving the
first reviewable result. Local fixture measurement shows rendering and
validation are below the interaction budget; provider network time dominates.
Streaming can be reconsidered only if beta measurements show a meaningful
reduction in time to first reviewable candidate, not merely time to first byte.
