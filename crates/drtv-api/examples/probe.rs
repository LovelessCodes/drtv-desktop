//! A live read of DR's front page, for checking the model against the service by hand.
//!
//! `cargo run -p drtv-api --example probe` — needs network access and a Danish egress, and prints
//! what the desktop client would draw rather than what the JSON says.
//!
//! The page it prints is the one the app shows: dr.dk's composition, read out of the site's markup
//! and filled from the web service, with every item matched back to the numeric id the television
//! service speaks. `--television` prints the other edition instead, which is what the app falls back
//! to if the site's markup moves.

use std::collections::BTreeMap;

use drtv_api::{api, card, web};

fn main() {
    let television = std::env::args().any(|arg| arg == "--television");
    let universe = drtv_api::auth::universe();
    let watches = BTreeMap::new();

    let (page, name) = if television {
        let Some(page) = api::home(&universe) else {
            eprintln!("the television front page did not answer");
            std::process::exit(1);
        };
        (page, "television")
    } else {
        let Some(page) = web::page() else {
            eprintln!("dr.dk's front page could not be read");
            std::process::exit(1);
        };
        (page, "dr.dk")
    };

    let mut shelves = card::shelves(&page, &watches);
    println!("{name}: {} entries, {} shelves", page.entries.len(), shelves.len());

    let pending = card::pending_list_ids(&shelves);
    if !pending.is_empty() {
        println!("{} rows to fetch", pending.len());
        let lists = if television { api::lists(&pending, &universe) } else { web::lists(&pending) };
        card::fill_lists(&mut shelves, &lists, &watches);
    }

    for shelf in &shelves {
        let band = if shelf.hero { " [band]" } else { "" };
        let waiting = if shelf.pending { " (not fetched)" } else { "" };
        println!("\n— {}{band}{waiting} ({})", shelf.title, shelf.items.len());
        for c in shelf.items.iter().take(6) {
            println!(
                "   {:<44} id={:<9} {:<10} {}",
                c.title,
                c.id,
                c.kicker(),
                if c.poster.is_empty() { "(no art)" } else { "art" }
            );
        }
    }
}
