//! Import Andante CSVs into a database from the command line.
//!   cargo run -p practice-core --example import_andante -- <db> <guitar|piano> <file.csv>
//! Only exact-name duplicates are combined; review the rest in the app.
use practice_core::andante::{import, parse_csv};
use practice_core::{open, Instrument};
use std::collections::HashMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: import_andante <db> <guitar|piano> <file.csv>");
        std::process::exit(2);
    }
    let inst = Instrument::parse(&args[2]).expect("instrument must be guitar or piano");
    let rows = parse_csv(std::fs::File::open(&args[3]).expect("open csv")).expect("parse csv");
    let mut conn = open(&args[1]).expect("open db");
    let r = import(&mut conn, inst, &args[3], &rows, &HashMap::new()).expect("import");
    println!(
        "{} rows, {} inserted, {} already imported, {:.1} hours",
        r.rows,
        r.inserted,
        r.already_imported,
        r.minutes as f64 / 60.0
    );
}
