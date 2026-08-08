# Security policy

Please report suspected vulnerabilities privately to the repository maintainers
before opening a public issue. Include the affected version, operating system,
shell, reproduction steps, and whether a credential or generated context was
involved. Do not include API keys, tokens, private filenames, or command history.

The project runs `cargo deny check` in CI for advisories, licenses, bans, and
source policy, and keeps provider fixtures sanitized. A
release is not considered stable while a critical terminal-restoration or
unconfirmed high-risk execution defect remains open.
