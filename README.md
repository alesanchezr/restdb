# restdb

Point it at any REST API, get a SQL database that stays fresh.

That was the idea. It failed. This repository holds a small reconstruction of the experiment and a benchmark, so the reasons are measurable and not just told.

**This is not the original code.** The original beta was written in Rust and deleted. What is here was rebuilt in December 2026 to reproduce the core loop and put numbers on it. The numbers describe this reconstruction, not the original beta.

Full write-up: [alesanchezr.com/products/restdb](https://alesanchezr.com/products/restdb)

## What it does

1. Takes one endpoint of a REST API.
2. Follows every resource URL it finds in the JSON, recursively, until nothing is left.
3. Stores each response as raw JSON keyed by its URL in SQLite.
4. Answers SQL queries from that local copy.
5. Re-checks every URL with its `ETag` to see what changed.

## Results

Test API: 4,021 linked resources (20 cohorts, 1,000 students, 3,000 assignments), 739 KB of JSON, 25 ms per request. Median of 3 runs.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="results/chart-dark.svg">
  <img src="results/chart-light.svg" alt="Dumbbell chart on a log scale. One student and its cohort: 0.004 ms from the local copy, 51.5 ms over the API. Average grade per cohort: 16.1 ms from the local copy, 6.99 s over the API." width="860">
</picture>

### The same question, asked two ways

| Question | Over the API | From the local copy (SQL) | Difference |
|---|---|---|---|
| One student and its cohort | 51.5 ms (2 requests) | 0.004 ms | over 10,000× faster |
| Average grade per cohort | 6.99 s (every resource) | 16.1 ms | about 430× faster |

### What the copy costs

| Step | Time | Requests |
|---|---|---|
| Build the copy: crawl everything once | 6.99 s | 4,021 |
| Save it to SQLite | 12 ms | 0 |
| Keep it fresh: re-check every URL, nothing changed | 6.99 s | 4,021 |

<details>
<summary>All measurements, with and without added latency</summary>

Crawl concurrency: 16.

| | No added latency | 25 ms per request |
|---|---|---|
| Full crawl | 1.25 s | 6.99 s |
| Store into SQLite | 12 ms | 12 ms |
| SQL: one student joined to its cohort | 0.004 ms | 0.004 ms |
| SQL: students per cohort | 0.95 ms | 0.97 ms |
| SQL: average grade per cohort, 3-way join over 3,000 assignments | 16.2 ms | 16.1 ms |
| Live API: one student and its cohort (2 requests) | 0.21 ms | 51.5 ms |
| Live API: average grade per cohort | one full crawl, 1.25 s | one full crawl, 6.99 s |
| Revalidate all 4,021 URLs, nothing changed | 1.23 s | 6.99 s |

Raw output: [`results/2026-12-05-raw.txt`](results/2026-12-05-raw.txt)

</details>

### What the numbers say

**The read side works.** At 25 ms per request, a lookup that costs 51.5 ms over the API costs 0.004 ms on the local copy. A question that needs the whole dataset takes 16 ms locally and about 7 seconds over the API. This is the "instant results" the project was after.

**The freshness side is the problem.** Checking whether anything changed took as long as the first crawl: 6.99 s for 4,021 resources, even though every response was an empty `304`. The cost is the number of requests, not the size of the data. A larger API or a rate limit makes this the bottleneck, and the only ways around it are hooks or hand-set intervals per path.

**It only works because the API was built for it.** The test API puts a URL on every relation and an `ETag` on every response. Most real APIs return IDs, not URLs, and few send reliable cache headers. Each gap needs configuration for that specific API, and that breaks the zero-config promise that was the whole product.

## Limits of this benchmark

- The API runs on localhost. "25 ms per request" is a sleep in the server, not a real network.
- The test server is Python's `http.server`, so the no-latency crawl rate (about 3,200 requests per second) is bounded by the server, not by the crawler.
- The store is in-memory SQLite. The original design named DuckDB.
- No pagination, authentication, rate limiting, or deletions are exercised.
- Environment: 2 vCPU Intel Xeon 2.10 GHz, Linux 6.18, rustc 1.97.0, Python 3.13.

## Reproduce

```bash
# terminal 1: the test API (set DELAY_MS to add latency per request)
DELAY_MS=25 python3 mock_api.py 8077

# terminal 2
cargo build --release
./target/release/restdb_bench http://127.0.0.1:8077/cohorts 16
```

## Files

- `src/main.rs`: crawler, SQLite store, query timings, live-call baseline, revalidation pass.
- `mock_api.py`: the linked test API with ETags.
- `results/`: raw benchmark output and the chart.
- `scripts/make_chart.py`: redraws the chart from the numbers above.
