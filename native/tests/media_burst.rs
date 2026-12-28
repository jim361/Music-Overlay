// Exercise the actual completion/cancellation loop with a slow stand-in for
// WinRT. No player, user metadata, network or interactive desktop is needed.
#![allow(dead_code)]
include!("../src/media.rs");

struct SlowRead(Instant);

#[allow(non_snake_case)] // Match the WinRT API used by complete!.
impl SlowRead {
    fn Status(&self) -> Result<(u32,), ()> {
        Ok(((self.0.elapsed() >= Duration::from_millis(250)) as u32,))
    }
    fn GetResults(&self) -> Result<(), ()> {
        Ok(())
    }
    fn Cancel(&self) -> Result<(), ()> {
        Ok(())
    }
    fn Close(&self) -> Result<(), ()> {
        Ok(())
    }
}

fn read(shared: &Shared, request: &Request) -> Option<()> {
    complete!(
        shared,
        request,
        Ok::<_, ()>(SlowRead(Instant::now())),
        REPLACE_READ
    );
    Some(())
}

#[test]
#[ignore = "10-second synthetic stress test"]
fn slow_reads_survive_ten_seconds_of_unrelated_session_events() {
    let shared = Arc::new(Shared::new(Source::Auto));
    let worker = MediaWorker {
        shared: shared.clone(),
    };
    let first = shared.next(Instant::now()).unwrap();
    let sample = || Sample {
        snapshot: Snapshot {
            title: "Test".into(),
            ..Snapshot::default()
        },
        measured_at: Instant::now(),
    };
    shared.publish(&first, sample());
    assert!(worker.try_recv().unwrap().has_media());
    let events = shared.clone();
    let sender = thread::spawn(move || {
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(100));
            events.signal(SCAN);
        }
    });
    shared.signal(MEDIA);
    let mut attempts = 0;
    let mut completed = 0;
    let mut expired = false;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        let request = shared
            .next(Instant::now() + Duration::from_millis(100))
            .unwrap();
        attempts += 1;
        let done = read(&shared, &request).is_some();
        expired |= worker.try_recv().is_some_and(|s| !s.has_media());
        if done {
            completed += 1;
            shared.publish(&request, sample());
        }
        shared.pause(&request, Duration::from_millis(35), 0);
    }
    sender.join().unwrap();
    eprintln!("250ms reads completed {completed}/{attempts}, 100 scans, expired={expired}");
    assert!(completed > 0 && !expired);
    assert_eq!(completed, attempts);
}
