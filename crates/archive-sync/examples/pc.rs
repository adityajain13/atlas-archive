//! A headless PC for automatic tests. It opens a library, listens on the normal ports,
//! accepts pairing with a fixed code, then keeps serving sessions and prints one line
//! per event:
//!
//!   listening
//!   paired <name>
//!   synced in=<n> out=<n>
//!   fics <count>
//!
//! Usage: cargo run -p archive-sync --example pc --features test-code -- <library folder> <6 digit code>
//!
//! The fixed code exists only in this example, behind the `test-code` feature. The app
//! always makes a random code.

use archive_library::Library;
use archive_sync::{Event, Server, ServerConfig, DISCOVERY_PORT, PORT};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(
        args.next()
            .expect("usage: pc <library folder> <6 digit code>"),
    );
    let code = args
        .next()
        .expect("usage: pc <library folder> <6 digit code>");

    let library = Arc::new(Library::open(&folder).expect("the library opens"));
    let for_events = library.clone();
    let on_event = Arc::new(move |event: Event| {
        match event {
            Event::Listening { .. } => println!("listening"),
            Event::Paired { name, .. } => println!("paired {name}"),
            Event::Synced {
                changes_in,
                changes_out,
                ..
            } => {
                println!("synced in={changes_in} out={changes_out}");
                let fics = for_events.list_fics().map(|f| f.len()).unwrap_or(0);
                println!("fics {fics}");
            }
            Event::Failed { message } => println!("failed {message}"),
            Event::Progress { .. } => {}
        }
        let _ = std::io::stdout().flush();
    });

    let config = ServerConfig {
        data_dir: folder.join("sync"),
        port: PORT,
        discovery_port: DISCOVERY_PORT,
        pairing_ttl: Duration::from_secs(24 * 60 * 60),
        on_event,
    };
    let server = Server::start(library, config).expect("the PC starts listening");
    server
        .start_pairing_with_code(&code)
        .expect("the code opens");
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}
