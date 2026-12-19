use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::time::Instant;

use bdn::dsl::{self, encode_i8_text};
use bdn::engine::Engine;
use bdn::quant;

fn main() {
    if let Err(e) = run() {
        eprintln!("bdn: {e}");
        std::process::exit(1);
    }
}

fn run() -> bdn::Result<()> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        print_help();
        return Ok(());
    }
    let cmd = args.remove(0);
    match cmd.as_str() {
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        "create" => {
            let path = arg_path(&args, 0)?;
            Engine::create(&path)?;
            println!("created {}", path.display());
            Ok(())
        }
        "exec" => cmd_exec(&args),
        "compact" => {
            let path = arg_path(&args, 0)?;
            let mut eng = Engine::open(&path)?;
            let stats = eng.compact()?;
            print_stats(&stats);
            Ok(())
        }
        "stats" => {
            let path = arg_path(&args, 0)?;
            let eng = Engine::open(&path)?;
            print_stats(&eng.stats());
            Ok(())
        }
        "repl" => cmd_repl(&args),
        "bench" => cmd_bench(),
        other => {
            eprintln!("unknown command: {other}");
            print_help();
            std::process::exit(2);
        }
    }
}

fn print_help() {
    println!(
        "\
BDN — Base de Datos numérica

Usage:
  bdn create <db>
  bdn exec <db> [--binary] [text-or-hex]
  bdn compact <db>
  bdn stats <db>
  bdn repl <db>
  bdn bench

Text DSL example:
  bdn exec data.bdn \"1 1 4 0\"
"
    );
}

fn arg_path(args: &[String], idx: usize) -> bdn::Result<PathBuf> {
    args.get(idx)
        .map(PathBuf::from)
        .ok_or(bdn::Error::InvalidArgument("missing database path"))
}

fn print_stats(stats: &bdn::Stats) {
    println!(
        "collections={} live_records={} frames={} bytes={} links={}",
        stats.collections, stats.live_records, stats.frames, stats.bytes, stats.links
    );
}

fn cmd_exec(args: &[String]) -> bdn::Result<()> {
    if args.is_empty() {
        return Err(bdn::Error::InvalidArgument("missing database path"));
    }
    let path = PathBuf::from(&args[0]);
    let mut binary = false;
    let mut rest = Vec::new();
    for a in &args[1..] {
        if a == "--binary" {
            binary = true;
        } else {
            rest.push(a.clone());
        }
    }
    let mut eng = Engine::open_or_create(&path)?;
    if binary {
        let input = if rest.is_empty() {
            let mut buf = Vec::new();
            io::stdin().read_to_end(&mut buf)?;
            buf
        } else {
            parse_hex(&rest.join(""))?
        };
        let out = dsl::exec_binary(&mut eng, &input)?;
        io::stdout().write_all(&out)?;
    } else {
        let input = if rest.is_empty() {
            let mut s = String::new();
            io::stdin().read_to_string(&mut s)?;
            s
        } else {
            rest.join(" ")
        };
        let out = dsl::exec_text(&mut eng, &input)?;
        println!("{out}");
    }
    eng.flush()?;
    Ok(())
}

fn cmd_repl(args: &[String]) -> bdn::Result<()> {
    let path = arg_path(args, 0)?;
    let mut eng = Engine::open_or_create(&path)?;
    let stdin = io::stdin();
    let mut line = String::new();
    loop {
        line.clear();
        eprint!("bdn> ");
        let _ = io::stderr().flush();
        if stdin.read_line(&mut line)? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "quit" || trimmed == "exit" {
            break;
        }
        match dsl::exec_text(&mut eng, trimmed) {
            Ok(out) => println!("{out}"),
            Err(e) => println!("255 {} 0", e.code()),
        }
    }
    eng.flush()?;
    Ok(())
}

fn parse_hex(s: &str) -> bdn::Result<Vec<u8>> {
    let clean: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 {
        return Err(bdn::Error::InvalidArgument("odd hex length"));
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    let bytes = clean.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hex = std::str::from_utf8(&bytes[i..i + 2]).unwrap();
        let v =
            u8::from_str_radix(hex, 16).map_err(|_| bdn::Error::InvalidArgument("invalid hex"))?;
        out.push(v);
        i += 2;
    }
    Ok(out)
}

fn cmd_bench() -> bdn::Result<()> {
    println!("BDN release benchmark");
    println!(
        "{:<8} {:<8} {:>12} {:>14} {:>14} {:>12} {:>12}",
        "n", "dim", "insert/s", "search_p50", "search_avg", "file_bytes", "build_ms"
    );

    for &dim in &[128usize, 384] {
        for &n in &[10_000usize, 100_000] {
            let row = run_one_bench(n, dim)?;
            println!(
                "{:<8} {:<8} {:>12.0} {:>11.1} µs {:>11.1} µs {:>12} {:>12.1}",
                n,
                dim,
                row.insert_per_s,
                row.search_p50_us,
                row.search_avg_us,
                row.file_bytes,
                row.build_ms
            );
        }
    }
    Ok(())
}

struct BenchRow {
    insert_per_s: f64,
    search_p50_us: f64,
    search_avg_us: f64,
    file_bytes: u64,
    build_ms: f64,
}

fn run_one_bench(n: usize, dim: usize) -> bdn::Result<BenchRow> {
    let dir = std::env::temp_dir().join(format!("bdn-bench-{n}-{dim}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    let path = dir.join("bench.bdn");

    let mut eng = Engine::create(&path)?;
    eng.create_collection(1, dim as u16)?;

    let mut rng = Lcg::new(0xC0FFEE ^ ((n as u64) << 16) ^ dim as u64);
    let mut vectors: Vec<Vec<f32>> = Vec::with_capacity(n);
    for _ in 0..n {
        vectors.push(random_unit(&mut rng, dim));
    }

    let t0 = Instant::now();
    for (i, v) in vectors.iter().enumerate() {
        let payload = (i as u32).to_le_bytes();
        eng.insert_f32(1, i as u32, v, &payload)?;
    }
    eng.flush()?;
    let insert_elapsed = t0.elapsed();
    let insert_per_s = n as f64 / insert_elapsed.as_secs_f64();

    // Warmup + timed top-10 searches.
    let queries = 64usize.min(n);
    for i in 0..8.min(queries) {
        let _ = eng.search_f32(1, 10, &vectors[i])?;
    }
    let mut samples = Vec::with_capacity(queries);
    for i in 0..queries {
        let q = &vectors[(i * 97) % n];
        let t = Instant::now();
        let hits = eng.search_f32(1, 10, q)?;
        samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
        if hits.is_empty() {
            return Err(bdn::Error::Corrupt("empty search during bench"));
        }
    }
    samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let search_p50_us = samples[samples.len() / 2];
    let search_avg_us = samples.iter().sum::<f64>() / samples.len() as f64;
    let file_bytes = fs::metadata(&path)?.len();

    // Also exercise the text DSL path quickly so the bench covers it.
    let qtokens = {
        let q = quant::quantize_f32(&vectors[0])?;
        q.q.iter()
            .map(|&v| encode_i8_text(v).to_string())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let _ = dsl::exec_text(&mut eng, &format!("5 1 10 {qtokens} 0"))?;

    let _ = fs::remove_dir_all(&dir);
    Ok(BenchRow {
        insert_per_s,
        search_p50_us,
        search_avg_us,
        file_bytes,
        build_ms: insert_elapsed.as_secs_f64() * 1000.0,
    })
}

struct Lcg(u64);
impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as u32
    }
    fn next_f32(&mut self) -> f32 {
        (self.next_u32() as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn random_unit(rng: &mut Lcg, dim: usize) -> Vec<f32> {
    let mut v: Vec<f32> = (0..dim).map(|_| rng.next_f32()).collect();
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-12);
    for x in &mut v {
        *x /= norm;
    }
    v
}
