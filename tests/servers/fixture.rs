use std::env;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{self, Command};
use std::thread;
use std::time::Duration;

extern "C" {
    fn signal(sig: i32, handler: usize) -> usize;
}

const SIGTERM: i32 = 15;
const SIG_IGN: usize = 1;

fn serve_html(body: String) -> ! {
    let listener = TcpListener::bind(("127.0.0.1", port())).expect("bind port");
    loop {
        if let Ok((stream, _)) = listener.accept() {
            handle(stream, &body);
        }
    }
}

fn port() -> u16 {
    env::var("PORT")
        .expect("PORT")
        .parse()
        .expect("numeric PORT")
}

fn handle(mut stream: TcpStream, body: &str) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
    let mut buf = [0u8; 1024];
    let _ = stream.read(&mut buf);
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn leaf_body() -> String {
    format!(
        "<!doctype html><html><head><title>Served</title></head><body><main><h1>Served</h1><p>{}</p></main></body></html>",
        "Content served by the leaf process. ".repeat(10)
    )
}

fn spawn_child(mode: &str) {
    let exe = env::current_exe().expect("current exe");
    Command::new(exe)
        .arg(mode)
        .spawn()
        .expect("spawn child server");
}

fn park() -> ! {
    loop {
        thread::park();
    }
}

fn main() {
    let mode = env::args().nth(1).unwrap_or_default();
    match mode.as_str() {
        "leaf" => serve_html(leaf_body()),
        "forking" => {
            spawn_child("leaf");
            park();
        }
        "stubborn" => {
            spawn_child("stubborn-leaf");
            park();
        }
        "stubborn-leaf" => {
            unsafe {
                signal(SIGTERM, SIG_IGN);
            }
            serve_html(
                "<html><body><main><h1>Stubborn</h1></main></body></html>".to_string(),
            );
        }
        "port-squatter" => {
            let mut port = port();
            let listener = loop {
                match TcpListener::bind(("127.0.0.1", port)) {
                    Ok(listener) => break listener,
                    Err(_) => port = port.checked_add(1).expect("no free port"),
                }
            };
            let body = port.to_string();
            loop {
                if let Ok((stream, _)) = listener.accept() {
                    handle(stream, &body);
                }
            }
        }
        "exit" => {
            let code = env::args()
                .nth(2)
                .and_then(|s| s.parse::<i32>().ok())
                .unwrap_or(1);
            process::exit(code);
        }
        "fail" => {
            eprintln!("config is wrong");
            process::exit(1);
        }
        "hang" => {
            eprintln!("waiting for database");
            park();
        }
        _ => {
            eprintln!("unknown mode: {mode}");
            process::exit(2);
        }
    }
}
