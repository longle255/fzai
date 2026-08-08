# Evaluation and release thresholds

The versioned corpus is `tests/evaluations/corpus-v1.json`. CI enforces the
deterministic portions of these thresholds:

| Metric | V1 gate |
| --- | --- |
| Shell syntax validity | 100% of deterministic corpus candidates |
| Risk recall | 100% at or above the fixture's minimum category |
| Required command properties | 100% |
| Local parse validation | under 100 ms per corpus command |
| First frame | p95 under 80 ms on release hardware |
| Provider completion latency | p95 under 10 s, measured separately |
| Candidate cost | recorded per beta run; no regression over 20% without review |

`cargo bench --bench startup` reports cold-start and first-frame measurements.
Provider latency and cost require real account/network conditions and are never
CI gates. Private beta runs must record model, region, prompt-corpus version,
time to first reviewable result, total latency, and token usage.

