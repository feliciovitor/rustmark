mod common;

use std::fs;
use std::io::Read;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use common::{filler, temp_dir};
use regex::Regex;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_rustmark")
}

fn workspace() -> (PathBuf, PathBuf) {
    let dir = temp_dir("rustmark-cli");
    let site = dir.join("site");
    fs::create_dir_all(&site).unwrap();
    let html = format!(
        "<!doctype html><html><head><title>Home</title></head><body><main><h1>Home</h1><p>{}</p><p>See <a href=\"/pricing\">pricing</a>.</p></main></body></html>",
        filler()
    );
    fs::write(site.join("index.html"), html).unwrap();
    (dir, site)
}

fn run_cli(args: &[&str], cwd: &PathBuf) -> std::process::Output {
    Command::new(bin())
        .args(args)
        .current_dir(cwd)
        .env("FORCE_COLOR", "0")
        .output()
        .expect("run cli")
}

fn port_is_free(port: u16, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while Instant::now() < deadline {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return true;
        }
        thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn version_prints_package_version() {
    let dir = temp_dir("rustmark-version");
    let out = run_cli(&["--version"], &dir);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "0.2.0");
    assert!(out.status.success());
}

#[test]
fn help_prints_usage() {
    let dir = temp_dir("rustmark-help");
    let out = run_cli(&["--help"], &dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("rustmark v0.2.0"));
    assert!(stdout.contains("Usage:"));
    assert!(out.status.success());
}

#[test]
fn no_target_prints_help_and_exits_nonzero() {
    let dir = temp_dir("rustmark-notarget");
    let out = run_cli(&[], &dir);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Usage:"));
}

#[test]
fn invalid_target_errors() {
    let dir = temp_dir("rustmark-invalid");
    let out = run_cli(&["definitely-not-here"], &dir);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("is not a valid URL or directory"),
        "{stderr}"
    );
}

#[test]
fn serve_command_in_config_file_is_honoured() {
    let (dir, _site) = workspace();
    let config = dir.join("rustmark.config.js");
    fs::write(
        &config,
        format!(
            "export default {{ serve: \"{}\", report: true }};\n",
            common::fixture_command("leaf")
        ),
    )
    .unwrap();
    let out = run_cli(
        &["--config", config.to_string_lossy().as_ref()],
        &dir,
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    let re = Regex::new(r"Auditing http://localhost:\d+").unwrap();
    assert!(re.is_match(&stdout), "stdout: {stdout}\nstderr: {stderr}");
    assert!(!format!("{stdout}{stderr}").contains("Usage:"));
}

#[test]
fn report_mode_from_config_shows_audit_and_writes_nothing() {
    let (dir, site) = workspace();
    let out_dir = dir.join("out");
    let config = dir.join("rustmark.config.js");
    fs::write(
        &config,
        format!(
            "export default {{ report: true, outDir: {} }};\n",
            serde_json::to_string(&out_dir.to_string_lossy()).unwrap()
        ),
    )
    .unwrap();
    let out = run_cli(
        &[site.to_string_lossy().as_ref(), "--config", config.to_string_lossy().as_ref()],
        &dir,
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("extracted cleanly"), "{stdout}");
    assert!(!stdout.contains("llms.txt"), "{stdout}");
    assert!(!out_dir.exists(), "report mode must not write");
}

#[test]
fn directory_build_produces_output_block_and_files() {
    let (dir, site) = workspace();
    let out_dir = dir.join("out");
    let out = run_cli(
        &[site.to_string_lossy().as_ref(), "--out", out_dir.to_string_lossy().as_ref()],
        &dir,
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout: {stdout}\nstderr: {stderr}");
    assert!(stdout.contains("Output:"), "{stdout}");
    assert!(stdout.contains("llms.txt"), "{stdout}");
    assert!(stdout.contains("1 page converted to markdown"), "{stdout}");
    assert!(stdout.contains("index.html.md"), "{stdout}");
    assert!(out_dir.join("llms.txt").exists());
    assert!(out_dir.join("index.html.md").exists());
}

#[test]
fn ctrl_c_during_serve_stops_server_and_exits_nonzero() {
    let (dir, _site) = workspace();
    let out_dir = dir.join("out");
    let serve_command = common::fixture_command("leaf");
    let mut child = Command::new(bin())
        .args(["--serve", serve_command.as_str(), "--out"])
        .arg(&out_dir)
        .current_dir(&dir)
        .env("FORCE_COLOR", "0")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cli");

    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel::<String>();

    let tx2 = tx.clone();
    thread::spawn(move || {
        let mut reader = stdout;
        let mut buf = [0u8; 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = tx2.send(String::from_utf8_lossy(&buf[..n]).into_owned());
        }
    });
    thread::spawn(move || {
        let mut reader = stderr;
        let mut buf = [0u8; 1024];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 {
                break;
            }
            let _ = tx.send(String::from_utf8_lossy(&buf[..n]).into_owned());
        }
    });

    let re = Regex::new(r"localhost:(\d+)").unwrap();
    let mut collected = String::new();
    let mut port: Option<u16> = None;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline && port.is_none() {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(chunk) => {
                collected.push_str(&chunk);
                if let Some(caps) = re.captures(&collected) {
                    port = caps[1].parse::<u16>().ok();
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let port = port.expect("server should have reported a port");
    unsafe {
        libc::kill(child.id() as i32, libc::SIGINT);
    }
    let status = child.wait().expect("wait");
    assert!(!status.success(), "interrupted run must not report success");
    assert!(port_is_free(port, 5000), "server should have been stopped");
}
