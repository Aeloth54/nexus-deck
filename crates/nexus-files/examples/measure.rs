//! `measure FOLDER WORDS…`: lists the disks of this PC in that folder, then times the searches.
use std::time::{Duration, Instant};

fn main() {
    let mut words = std::env::args().skip(1);
    let Some(home) = words.next() else { return };
    let start = Instant::now();
    nexus_files::start(home.into());
    while !nexus_files::find("", &[], Default::default()).ready
        && start.elapsed() < Duration::from_secs(900)
    {
        std::thread::sleep(Duration::from_millis(500));
    }
    println!("ready after {} s", start.elapsed().as_secs());
    for text in words {
        for _ in 0..2 {
            let start = Instant::now();
            let found = nexus_files::find(&text, &[], Default::default()).list;
            println!(
                "{text}: {} in {} ms",
                found.len(),
                start.elapsed().as_millis()
            );
            for f in found.iter().take(4) {
                println!("    {} · {}", f.name, f.path);
            }
        }
    }
    if std::env::var_os("STAY").is_some() {
        std::thread::sleep(Duration::from_secs(90));
    }
}
