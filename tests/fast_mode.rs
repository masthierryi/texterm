use std::process::Command;
use std::time::{Duration, Instant};

fn check_fixture(name: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_texterm"))
        .arg("--check-fast-mode")
        .arg(format!("tests/fixtures/{name}.tex"))
        .spawn()
        .expect("start texterm");
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().expect("poll texterm") {
            assert!(status.success(), "{name} failed with {status}");
            return;
        }
        if start.elapsed() >= Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{name} exceeded the ten-second parsing limit");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

macro_rules! fixture {
    ($name:ident) => {
        #[test]
        fn $name() {
            check_fixture(stringify!($name));
        }
    };
}

fixture!(math);
fixture!(nested_lists);
fixture!(tabular);
fixture!(portuguese);
fixture!(unicode);
fixture!(malformed);
