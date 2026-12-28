---
title: "Start the largest missing file first and interleave the rest"
date: 2026-12-28
status: current
superseded_by: []
issues: [1285]
prs: []
area: install-offline
---

# Start the largest missing file first and interleave the rest, 2026-12-28

On library `v9db08269c0e7b37f`, the 15,452,622-byte search index was file 284 of 286.
Once all the small requests had started, only one worker had much left to do.
Starting the index first lets it share the connection with the other two workers.
Those workers take alternately from the smaller and larger halves of the remaining
files, each in ascending size order. That leaves more bytes per request for when
the third worker becomes free. The split happens after checking the cache and
copying reusable files, so an update or resume gets its own order.

In a local Chromium trial on the 1.6.1 installer at 12 Mbit/s and 80 ms latency,
the longest gap between starts, including the tail until the last response ended,
fell from 10.85 s to 1.07 s with the index first. Alternating the smallest and
largest remaining files gave a 0.94 s gap. Alternating the two ascending halves gave 0.59 s. The peak
starts in a sliding second were 21, 20, 18 and 16 respectively. These were fresh
downloads using a local test server to vary the order. Timing depends on the
connection and the browser. Three busy workers can still start many small files
quickly. There is no rate limit or extra wait.

For a comparison on two built sites, run the [local measurement](../../tests/e2e/measure-downloads.mjs)
from the repository root on each, using the same library and Playwright version.

```sh
heavy node tests/e2e/measure-downloads.mjs path/to/dist > target/requests.jsonl
```

The script uses Chromium with the Pixel 7 preset at 60 Mbit/s and 20 ms latency
and at 12 Mbit/s and 80 ms latency. It measures a fresh install, an update from
a synthetic version with every other file reusable, and a resume with the first
third cached. It checks each request against the server log, counting retries
and excluding setup, the manifest, local reads and copies. The times in each
request row are the start and response end in milliseconds from the button click.
Ready means the primary navigation appeared or Settings reported the update done.

The peak counts starts in every half-open window beginning at a request start.
The median and population standard deviation sample complete windows every
50 ms from the first start through the last response. Only the peak is available
when the transfer is shorter than the window.
