# Configuration

Configuration precedence is `CLI > environment > user config > defaults`.
`fzai doctor` prints the resolved config path. On macOS it lives below the user
Application Support directory; on Linux it follows the XDG config directory.

```toml
model = "gpt-5-mini"
timeout_seconds = 20
max_candidates = 4
debug = false
include_directory = false
include_git = false

[keys]
next = "ctrl+j"
previous = "ctrl+k"
refine = "tab"
confirm_execute = "ctrl+y"
```

Environment equivalents are `FZAI_MODEL`, `FZAI_TIMEOUT_SECONDS`,
`FZAI_MAX_CANDIDATES`, `FZAI_DEBUG`, `FZAI_INCLUDE_DIRECTORY`, and
`FZAI_INCLUDE_GIT`. Credentials come from `OPENAI_API_KEY`. Set
`OPENAI_BASE_URL` to route requests through a custom OpenAI-compatible API base;
fzai appends `/responses`, so the value normally ends in `/v1`.

Plaintext `api_key` in the config is accepted only for migration compatibility,
emits a warning, and must be protected with mode 0600. Environment credentials
are preferred. Candidate count is limited to 1-4 and timeout to 1-120 seconds.

Supported configurable key commands are `cancel`, `insert`, `execute`,
`confirm_execute`, `refine`, `previous`, and `next`. `preview` remains accepted
as a compatibility alias for `refine`.
