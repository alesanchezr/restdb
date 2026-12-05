//! restdb reconstruction benchmark.
//!
//! Point it at one endpoint of a linked REST API. It follows every resource
//! URL it finds until nothing is left, stores each response as raw JSON keyed
//! by URL in SQLite, then measures:
//!   1. the crawl,
//!   2. SQL queries against the local copy,
//!   3. the same questions answered with live API calls,
//!   4. a revalidation pass that re-checks every URL with its ETag.
//!
//! Usage: restdb_bench <seed-url> [concurrency]

use rusqlite::{params, Connection};
use serde_json::Value;
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Fetched {
    url: String,
    etag: String,
    body: String,
}

fn origin_of(url: &str) -> String {
    // "http://host:port/path" -> "http://host:port"
    let after_scheme = url.find("://").map(|i| i + 3).unwrap_or(0);
    match url[after_scheme..].find('/') {
        Some(i) => url[..after_scheme + i].to_string(),
        None => url.to_string(),
    }
}

fn kind_of(url: &str, origin: &str) -> String {
    url[origin.len()..]
        .trim_start_matches('/')
        .split('/')
        .next()
        .unwrap_or("")
        .to_string()
}

/// Collect every string in the JSON that is a URL on the same origin.
fn collect_links(v: &Value, origin: &str, out: &mut Vec<String>) {
    match v {
        Value::String(s) if s.starts_with(origin) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| collect_links(x, origin, out)),
        Value::Object(o) => o.values().for_each(|x| collect_links(x, origin, out)),
        _ => {}
    }
}

fn crawl(seed: &str, origin: &str, workers: usize) -> (Vec<Fetched>, Duration) {
    let queue = Arc::new(Mutex::new(VecDeque::from([seed.to_string()])));
    let seen = Arc::new(Mutex::new(HashSet::from([seed.to_string()])));
    let in_flight = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel::<Fetched>();
    let agent = ureq::AgentBuilder::new()
        .max_idle_connections_per_host(workers)
        .timeout(Duration::from_secs(30))
        .build();

    let start = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..workers {
        let (queue, seen, in_flight) = (queue.clone(), seen.clone(), in_flight.clone());
        let (tx, agent, origin) = (tx.clone(), agent.clone(), origin.to_string());
        handles.push(thread::spawn(move || loop {
            let next = {
                let mut q = queue.lock().unwrap();
                let url = q.pop_front();
                if url.is_some() {
                    in_flight.fetch_add(1, Ordering::SeqCst);
                }
                url
            };
            let url = match next {
                Some(u) => u,
                None => {
                    if in_flight.load(Ordering::SeqCst) == 0 {
                        break;
                    }
                    thread::sleep(Duration::from_micros(200));
                    continue;
                }
            };
            if let Ok(resp) = agent.get(&url).call() {
                let etag = resp.header("ETag").unwrap_or("").to_string();
                if let Ok(body) = resp.into_string() {
                    if let Ok(json) = serde_json::from_str::<Value>(&body) {
                        let mut links = Vec::new();
                        collect_links(&json, &origin, &mut links);
                        let mut seen = seen.lock().unwrap();
                        let mut q = queue.lock().unwrap();
                        for link in links {
                            if seen.insert(link.clone()) {
                                q.push_back(link);
                            }
                        }
                    }
                    let _ = tx.send(Fetched { url, etag, body });
                }
            }
            in_flight.fetch_sub(1, Ordering::SeqCst);
        }));
    }
    drop(tx);
    let fetched: Vec<Fetched> = rx.iter().collect();
    for h in handles {
        h.join().unwrap();
    }
    (fetched, start.elapsed())
}

fn store(conn: &mut Connection, rows: &[Fetched], origin: &str) -> Duration {
    let start = Instant::now();
    conn.execute_batch(
        "CREATE TABLE resources (
             url  TEXT PRIMARY KEY,
             kind TEXT NOT NULL,
             etag TEXT NOT NULL,
             body TEXT NOT NULL
         ) WITHOUT ROWID;
         CREATE INDEX resources_kind ON resources(kind);",
    )
    .unwrap();
    let tx = conn.transaction().unwrap();
    {
        let mut stmt = tx
            .prepare("INSERT INTO resources (url, kind, etag, body) VALUES (?1, ?2, ?3, ?4)")
            .unwrap();
        for r in rows {
            stmt.execute(params![r.url, kind_of(&r.url, origin), r.etag, r.body])
                .unwrap();
        }
    }
    tx.commit().unwrap();
    start.elapsed()
}

fn percentile(sorted: &[Duration], p: f64) -> Duration {
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx]
}

fn time_query(conn: &Connection, sql: &str, runs: usize) -> (usize, Duration, Duration) {
    let mut stmt = conn.prepare(sql).unwrap();
    let mut rows_returned = 0;
    let mut samples = Vec::with_capacity(runs);
    for _ in 0..runs {
        let t = Instant::now();
        let mut rows = stmt.query([]).unwrap();
        let mut n = 0;
        while let Some(row) = rows.next().unwrap() {
            let _: rusqlite::types::Value = row.get(0).unwrap();
            n += 1;
        }
        samples.push(t.elapsed());
        rows_returned = n;
    }
    samples.sort();
    (rows_returned, percentile(&samples, 0.5), percentile(&samples, 0.95))
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let seed = args.get(1).expect("usage: restdb_bench <seed-url> [concurrency]");
    let workers: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(16);
    let origin = origin_of(seed);

    // 1. Crawl
    let (fetched, crawl_time) = crawl(seed, &origin, workers);
    let bytes: usize = fetched.iter().map(|f| f.body.len()).sum();
    println!("crawl.resources        {}", fetched.len());
    println!("crawl.bytes            {}", bytes);
    println!("crawl.concurrency      {}", workers);
    println!("crawl.seconds          {:.3}", crawl_time.as_secs_f64());
    println!(
        "crawl.requests_per_sec {:.0}",
        fetched.len() as f64 / crawl_time.as_secs_f64()
    );

    // 2. Store
    let mut conn = Connection::open_in_memory().unwrap();
    let store_time = store(&mut conn, &fetched, &origin);
    println!("store.ms               {:.1}", ms(store_time));

    // 3. SQL on the local copy
    let queries = [
        (
            "point_lookup_with_join",
            format!(
                "SELECT json_extract(s.body,'$.name'), json_extract(c.body,'$.name')
                 FROM resources s JOIN resources c ON c.url = json_extract(s.body,'$.cohort')
                 WHERE s.url = '{origin}/students/500'"
            ),
        ),
        (
            "students_per_cohort",
            "SELECT json_extract(body,'$.cohort'), count(*)
             FROM resources WHERE kind = 'students' GROUP BY 1"
                .to_string(),
        ),
        (
            "avg_grade_per_cohort_3way_join",
            "SELECT json_extract(c.body,'$.name'), avg(json_extract(a.body,'$.grade'))
             FROM resources a
             JOIN resources s ON s.url = json_extract(a.body,'$.student')
             JOIN resources c ON c.url = json_extract(s.body,'$.cohort')
             WHERE a.kind = 'assignments' GROUP BY 1"
                .to_string(),
        ),
    ];
    for (name, sql) in &queries {
        let (rows, p50, p95) = time_query(&conn, sql, 200);
        println!(
            "sql.{name:<32} rows={rows:<4} p50_ms={:.3} p95_ms={:.3}",
            ms(p50),
            ms(p95)
        );
    }

    // 4. Same point lookup with live API calls (student, then its cohort)
    let agent = ureq::AgentBuilder::new().build();
    let mut samples = Vec::new();
    for _ in 0..50 {
        let t = Instant::now();
        let s: Value = serde_json::from_str(
            &agent
                .get(&format!("{origin}/students/500"))
                .call()
                .unwrap()
                .into_string()
                .unwrap(),
        )
        .unwrap();
        let _c = agent
            .get(s["cohort"].as_str().unwrap())
            .call()
            .unwrap()
            .into_string()
            .unwrap();
        samples.push(t.elapsed());
    }
    samples.sort();
    println!(
        "live.point_lookup_2_requests            p50_ms={:.3} p95_ms={:.3}",
        ms(percentile(&samples, 0.5)),
        ms(percentile(&samples, 0.95))
    );
    println!(
        "live.avg_grade_per_cohort               needs every assignment, student and cohort: about one full crawl ({:.3} s)",
        crawl_time.as_secs_f64()
    );

    // 5. Revalidation: re-check every URL with If-None-Match
    let targets: Vec<(String, String)> = fetched
        .iter()
        .map(|f| (f.url.clone(), f.etag.clone()))
        .collect();
    let targets = Arc::new(Mutex::new(targets));
    let unchanged = Arc::new(AtomicUsize::new(0));
    let agent = ureq::AgentBuilder::new()
        .max_idle_connections_per_host(workers)
        .build();
    let start = Instant::now();
    let handles: Vec<_> = (0..workers)
        .map(|_| {
            let (targets, unchanged, agent) = (targets.clone(), unchanged.clone(), agent.clone());
            thread::spawn(move || loop {
                let next = targets.lock().unwrap().pop();
                let Some((url, etag)) = next else { break };
                if let Ok(resp) = agent.get(&url).set("If-None-Match", &etag).call() {
                    if resp.status() == 304 {
                        unchanged.fetch_add(1, Ordering::SeqCst);
                    }
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let reval = start.elapsed();
    println!("revalidate.requests    {}", fetched.len());
    println!("revalidate.unchanged   {}", unchanged.load(Ordering::SeqCst));
    println!("revalidate.seconds     {:.3}", reval.as_secs_f64());
}
