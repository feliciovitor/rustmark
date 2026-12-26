mod common;

use std::net::TcpListener;
use std::time::{Duration, Instant};

use rustmark::serve::{reserve_port, start_server, ServeOptions};
use rustmark::types::Config;

fn port_is_free(port: u16, timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    while Instant::now() < deadline {
        if TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[test]
fn reserve_port_returns_a_free_port() {
    let port = reserve_port().expect("port");
    assert!(port > 0);
    assert!(port_is_free(port, 5000));
}

#[test]
fn served_command_receives_reserved_port_and_is_crawled() {
    let server = start_server(
        &common::fixture_command("leaf"),
        ServeOptions::default(),
    )
    .expect("start");
    assert!(server.url.starts_with("http://localhost:"));
    let resp = ureq::get(&server.url).call().expect("fetch");
    assert_eq!(resp.status(), 200);
    let body = resp.into_string().unwrap();
    assert!(body.contains("Served"));
    server.stop();
}

#[test]
fn stop_kills_whole_process_group_not_just_child() {
    let server = start_server(
        &common::fixture_command("forking"),
        ServeOptions::default(),
    )
    .expect("start");
    let port = server.port;
    let resp = ureq::get(&server.url).call().expect("fetch");
    assert_eq!(resp.status(), 200);
    server.stop();
    assert!(port_is_free(port, 5000), "forked server still holding port");
}

#[test]
fn server_skipping_to_another_port_is_a_failure() {
    let squatter = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = squatter.local_addr().unwrap().port();
    // Hold the squatter port for the duration of the test.
    let command = format!("PORT={port} {}", common::fixture_command("port-squatter"));
    let options = ServeOptions {
        timeout_ms: 3000,
        ..Default::default()
    };
    let result = start_server(&command, options);
    match result {
        Ok(child) => {
            let body = ureq::get(&child.url).call().unwrap().into_string().unwrap();
            child.stop();
            assert_ne!(body, port.to_string(), "crawled a server we did not start");
        }
        Err(err) => {
            assert!(
                err.contains("Timed out") || err.contains("exited"),
                "{err}"
            );
        }
    }
    drop(squatter);
}

#[test]
fn stop_waits_for_group_not_just_leader() {
    let options = ServeOptions {
        grace_ms: 1500,
        ..Default::default()
    };
    let server = start_server(
        &common::fixture_command("stubborn"),
        options,
    )
    .expect("start");
    let port = server.port;
    let resp = ureq::get(&server.url).call().expect("fetch");
    assert_eq!(resp.status(), 200);
    server.stop();
    assert!(
        port_is_free(port, 5000),
        "SIGTERM-ignoring descendant must be killed before stop resolves"
    );
}

fn expect_err(result: Result<rustmark::serve::ServeHandle, String>) -> String {
    match result {
        Ok(handle) => {
            let url = handle.url.clone();
            handle.stop();
            panic!("expected an error, but server started at {url}");
        }
        Err(err) => err,
    }
}

#[test]
fn command_exiting_immediately_fails_fast_with_code() {
    let options = ServeOptions {
        timeout_ms: 10_000,
        ..Default::default()
    };
    let err = expect_err(start_server(&common::fixture_command("exit 3"), options));
    assert!(err.contains("exited with code 3"), "{err}");
}

#[test]
fn failing_server_reports_what_it_printed() {
    let options = ServeOptions {
        timeout_ms: 8000,
        ..Default::default()
    };
    let err = expect_err(start_server(
        &common::fixture_command("fail"),
        options,
    ));
    assert!(err.contains("exited with code 1"), "{err}");
    assert!(err.contains("Output from the server command"), "{err}");
    assert!(err.contains("config is wrong"), "{err}");
}

#[test]
fn server_that_never_comes_up_reports_output() {
    let options = ServeOptions {
        timeout_ms: 2500,
        ..Default::default()
    };
    let err = expect_err(start_server(
        &common::fixture_command("hang"),
        options,
    ));
    assert!(err.contains("Timed out"), "{err}");
    assert!(err.contains("waiting for database"), "{err}");
}

#[test]
fn end_to_end_serve_crawl_teardown() {
    let server = start_server(
        &common::fixture_command("leaf"),
        ServeOptions::default(),
    )
    .expect("start");
    let cfg = Config {
        url: Some(server.url.clone()),
        sitemap: Some(false),
        report: Some(true),
        ..Default::default()
    };
    let result = rustmark::agent_ready(&cfg).unwrap();
    assert_eq!(result.pages.len(), 1);
    assert!(
        result.pages[0]
            .markdown
            .contains("Content served by the leaf process"),
        "{}",
        result.pages[0].markdown
    );
    let port = server.port;
    server.stop();
    assert!(port_is_free(port, 5000));
}
