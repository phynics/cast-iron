---
title: "Chromium CI runs in five shards with weights 6:5:6:4:6"
date: 2026-12-31
status: current
superseded_by: []
issues: [1370]
prs: []
area: process
---

# Chromium CI runs in five shards with weights 6:5:6:4:6, 2026-12-31

Refs [#1370](https://github.com/phynics/cast-iron/issues/1370). This entry replaces
[the four-shard decision](2026-11-23-chromium-ci-runs-in-four-shards.md). Its account of how Playwright
places tests still holds for Playwright 1.65.2.

- **Problem.** The suite grew from 587 tests to 1,286 while the four shards kept the weights `3:3:1:2`.
  In the 12 latest full runs, shard 1 reached the 20-minute limit five times. A cancelled shard makes the
  whole run `cancelled`.
- **Measurement.** The test durations come from the shard logs of three full runs: 52722271041,
  52664795077 and 52717562266. They add up to 52.5, 50.0 and 56.6 minutes over 1,286 tests. The suite has
  1,288 tests now; one without a logged duration counts with the mean. The simulation takes the group order
  from Playwright itself and gives the shard sizes that `playwright test --list --shard` prints for the
  current weights: 440, 420, 146 and 282 tests.

  | Weights | Tests per shard | Longest shard in each run, minutes of test time |
  |---|---|---|
  | `3:3:1:2` (before) | 440, 420, 146, 282 | 17.3, 17.3, 19.0 |
  | `8:9:8:9` (best found for four shards) | 320, 331, 306, 331 | 15.2, 13.7, 15.8 |
  | `1:1:1:1:1` | 265, 252, 258, 256, 257 | 14.0, 13.2, 14.4 |
  | `6:5:6:4:6` (chosen) | 297, 238, 284, 187, 282 | 11.6, 10.6, 12.5 |

  A job adds about one minute of setup and reporting.
- **Five shards.** Four balanced shards leave about three minutes on the slowest measured run. Five leave
  about six, for one more runner. No test, assertion or project changes, and `timeout-minutes` stays 20.
- **Fixed waits.** The specs hold few `waitForTimeout` calls, most of them half a second to prove that
  something does *not* happen. Removing them would weaken those tests and save well under a minute.
- **When to measure again.** Measure the shard logs when the longest shard passes 15 minutes, or when a
  block's share of the tests changes much.
