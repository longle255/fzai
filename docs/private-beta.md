# Private beta gate

The private beta is a release gate, not an automated test. A beta run must use a
fixed binary version, prompt-corpus version, model, and compatibility matrix.
Do not record prompts, paths, commands, or credentials in the aggregate report.

For every failure, record only:

- anonymous session ID and environment class;
- category: intent, syntax, risk, latency, provider, rendering, shell semantics,
  terminal restoration, install, or documentation;
- frequency count and affected/total sessions;
- severity: critical, high, moderate, or low;
- reproducible sanitized fixture and linked issue;
- disposition: fix before release, accepted limitation, or deferred.

Prioritize by severity first, then frequency. Any unconfirmed high-risk
execution or terminal-restoration defect is critical and blocks stable release.
Authentication leakage, context leakage, or command/history loss also blocks
release regardless of frequency.

`FZ-607` is complete only after maintainers attach a dated aggregate report,
triage every critical/high failure, and update this file with the chosen stable
version. The current repository contains no beta evidence and therefore does
not claim this gate.

