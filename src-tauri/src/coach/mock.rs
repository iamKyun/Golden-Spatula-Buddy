use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpStream,
    time::Duration,
};

pub fn request(socket: &TcpStream) -> Result<Value> {
    request_with_auth(socket, None)
}
pub fn model_list(socket: &TcpStream, expected: Option<&str>) -> Result<()> {
    let (_, len) = headers(socket, expected, "GET /v1/models ")?;
    ensure!(len == 0, "model discovery sent a body");
    Ok(())
}
fn headers<'a>(
    socket: &'a TcpStream,
    expected: Option<&str>,
    path: &str,
) -> Result<(BufReader<&'a TcpStream>, usize)> {
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(socket);
    let mut header = String::new();
    reader.read_line(&mut header)?;
    ensure!(header.starts_with(path), "wrong path");
    let mut len = 0usize;
    let mut authorized = false;
    loop {
        header.clear();
        ensure!(reader.read_line(&mut header)? > 0, "missing header");
        if header.trim().is_empty() {
            break;
        }
        let (key, value) = header.split_once(':').context("header")?;
        if key.eq_ignore_ascii_case("authorization") {
            ensure!(
                !authorized && expected == Some(value.trim()),
                "unexpected mock authorization"
            );
            authorized = true;
        }
        if key.eq_ignore_ascii_case("content-length") {
            len = value.trim().parse()?;
        }
    }
    ensure!(
        authorized == expected.is_some(),
        "missing mock authorization"
    );
    Ok((reader, len))
}
pub fn request_with_auth(socket: &TcpStream, expected: Option<&str>) -> Result<Value> {
    let (mut reader, len) = headers(socket, expected, "POST /v1/chat/completions ")?;
    // The smoke-only guide upload also includes one in-memory JPEG.
    #[cfg(feature = "smoke")]
    let max = 512 * 1024;
    #[cfg(not(feature = "smoke"))]
    let max = 64000;
    ensure!((1..=max).contains(&len), "invalid body length");
    let mut body = vec![0; len];
    reader.read_exact(&mut body)?;
    let raw = std::str::from_utf8(&body)?;
    ensure!(
        ["preview", "feature", "portrait.localhost", "NEVER_SEND"]
            .iter()
            .all(|k| !raw.contains(k)),
        "private metadata in request"
    );
    let parsed: Value = serde_json::from_slice(&body)?;
    ensure!(
        len <= 64000 || parsed["messages"][1]["content"][1]["type"] == "image_url",
        "unexpected large request"
    );
    Ok(parsed)
}
pub fn respond(mut socket: &TcpStream, status: u16, body: &Value) -> Result<()> {
    let raw = body.to_string();
    write!(socket,"HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",raw.len(),raw)?;
    Ok(())
}
