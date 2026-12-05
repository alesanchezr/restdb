# restdb

Point it at any REST API, get a SQL database that stays fresh.

That was the idea. It worked, and it still failed. This repo shows both with numbers.

> This is a rebuild, not the original code. The original Rust beta was deleted. This version was written in December 2026 to measure the idea.

## How it works

1. You give it one API endpoint.
2. It follows every link it finds until nothing is left.
3. It saves everything in a local SQL database.
4. You query the database, not the API.

## Results

Test API with 4,021 resources and 25 ms per request.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="results/chart-dark.svg">
  <img src="results/chart-light.svg" alt="One student and its cohort: 0.004 ms from the local copy, 51.5 ms over the API. Average grade per cohort: 16.1 ms from the local copy, 6.99 s over the API." width="860">
</picture>

| | Over the API | On the local copy |
|---|---|---|
| One student joined to its cohort | 51.5 ms | 0.004 ms |
| Average grade per cohort (needs all the data) | about 7 s | 16 ms |
| Check whether anything changed | 6.99 s | n/a |

## What this means

**Queries are instant.** Reading from the local copy is hundreds to thousands of times faster than calling the API.

**Staying fresh is expensive.** Checking for changes took 6.99 s, the same as downloading everything the first time. It needs one request per resource, even when nothing changed.

**It only worked on a friendly API.** The test API puts a link on every relation and a version tag on every response. Most real APIs do neither, so each one needs its own configuration. That breaks the promise of "point it at any API."

Full story: [alesanchezr.com/products/restdb](https://alesanchezr.com/products/restdb)

## Run it

```bash
# terminal 1: the test API
DELAY_MS=25 python3 mock_api.py 8077

# terminal 2: the benchmark
cargo build --release
./target/release/restdb_bench http://127.0.0.1:8077/cohorts 16
```

## Good to know

- The test API runs on your machine. The 25 ms is a simulated delay, not a real network.
- The database is SQLite in memory. The original design used DuckDB.
- It does not test pagination, login, rate limits, or deleted data.
- Numbers are the median of 3 runs on a 2-CPU Linux machine. Raw output is in [`results/`](results/2026-12-05-raw.txt).
