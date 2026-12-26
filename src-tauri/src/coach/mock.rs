use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

pub fn request(socket: &TcpStream) -> Result<Value> {
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(socket);
    let mut header = String::new();
    reader.read_line(&mut header)?;
    ensure!(
        header.starts_with("POST /v1/chat/completions "),
        "wrong path"
    );
    let mut len = 0usize;
    loop {
        header.clear();
        ensure!(reader.read_line(&mut header)? > 0, "missing header");
        if header.trim().is_empty() {
            break;
        }
        let (key, value) = header.split_once(':').context("header")?;
        ensure!(
            !key.eq_ignore_ascii_case("authorization"),
            "unexpected auth on keyless local API"
        );
        if key.eq_ignore_ascii_case("content-length") {
            len = value.trim().parse()?;
        }
    }
    ensure!((1..=64000).contains(&len), "invalid body length");
    let mut body = vec![0; len];
    reader.read_exact(&mut body)?;
    let raw = std::str::from_utf8(&body)?;
    ensure!(
        ["preview", "feature", "portrait.localhost", "NEVER_SEND"]
            .iter()
            .all(|k| !raw.contains(k)),
        "private metadata in request"
    );
    Ok(serde_json::from_slice(&body)?)
}
pub fn respond(mut socket: &TcpStream, status: u16, body: &Value) -> Result<()> {
    let raw = body.to_string();
    write!(socket,"HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",raw.len(),raw)?;
    Ok(())
}
