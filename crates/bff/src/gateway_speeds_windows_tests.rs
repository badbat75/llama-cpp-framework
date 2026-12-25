//! OW5: on Windows the two routes ask the observer's pipe too. The pipe here is
//! the test's own, so it is opened and asked nothing (`crate::observer::open`).

use super::*;
use crate::observer::tests::{bind, LONG};
use crate::session::{self, SystemAuthenticator};
use std::io::Read;

#[tokio::test]
async fn ow5_the_speeds_are_asked_of_the_observer() {
    let connect: crate::Connect = Arc::new(|_| panic!("the manager is not asked"));
    let sessions = session::sessions_with_idle(
        Arc::new(SystemAuthenticator::new(connect)),
        Arc::new(std::time::Instant::now),
        session::fixed_idle(),
    );
    let alice = Identity {
        user: "alice".into(),
    };
    let (name, mut listener, _) = bind("speeds");
    // The accept has no bound of its own: what it saw is waited for instead.
    let (saw, seen) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for _ in 0..2 {
            let mut pipe = listener.accept(LONG).expect("accept");
            let read = pipe.read(&mut [0; 8]).expect("the client's close");
            let _ = saw.send(read);
        }
    });
    let holders = Holders {
        observer: name.into(),
        timeout: LONG,
    };
    let speeds = history::speeds(&sessions, "id", &alice, &holders, "5m", None, None).await;
    let list = history::list(&sessions, "id", &alice, &holders).await;
    assert_eq!(speeds.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(list.status(), StatusCode::SERVICE_UNAVAILABLE);
    for _ in 0..2 {
        assert_eq!(seen.recv_timeout(LONG / 4), Ok(0), "asked nothing");
    }
}
