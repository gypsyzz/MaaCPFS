//! The log lines of a recorded run (`maacpfs run --record <file>`), to compare them with those of another program.
//! Reports are not sent again.

use std::io::BufRead;

use maacpfs::{
    lines::{Outcome, Reader},
    protocol::{Task, msg},
};
use serde_json::Value;

fn main() {
    let file = std::env::args_os().nth(1).expect("usage: replay <file>");
    let messages: Vec<(i32, Value)> = std::io::BufReader::new(std::fs::File::open(file).unwrap()).lines().map(|line| serde_json::from_str(&line.unwrap()).unwrap()).collect();
    let mut reader = Reader::default();
    for (code, details) in &messages {
        if *code == msg::TASK_CHAIN_START {
            let kind = details["taskchain"].as_str().unwrap().to_owned();
            reader.appended(details["taskid"].as_i64().unwrap() as i32, &Task { id: String::new(), kind, name: String::new(), params: Default::default() });
        }
    }
    for (code, details) in messages {
        for outcome in reader.message(code, &details) {
            if let Outcome::Line(line) = outcome {
                println!("{} {}", format!("{:?}", line.level).to_uppercase(), line.text);
            }
        }
    }
    for line in reader.summary() {
        println!("INFO {}", line.text);
    }
}
