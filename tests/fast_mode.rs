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

#[test]
fn thesis_benchmark_parses_in_fast_mode() {
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_texterm"))
        .arg("--check-fast-mode")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/thesis_benchmark/main.tex"
        ))
        .status()
        .expect("start headless Fast Mode parser");
    assert!(status.success(), "thesis benchmark failed to parse");
}

#[test]
fn headless_benchmark_skips_missing_tex_engine() {
    let output = Command::new(env!("CARGO_BIN_EXE_texterm"))
        .env("PATH", "")
        .arg("--bench")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/examples/thesis_benchmark/main.tex"
        ))
        .output()
        .expect("start headless benchmark");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report = String::from_utf8(output.stdout).unwrap();
    assert!(report.contains("TeX engine not found (skipped)"));
    assert!(report.contains("Fast Mode HeightMap + math layout"));
    assert!(report.contains("Peak RSS"));
}
