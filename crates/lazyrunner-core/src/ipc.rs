//! A local control channel (a named pipe on Windows, a Unix socket elsewhere) that speaks one JSON object per line.
//! The tests drive lazyrunner through it: inject keys, read the frame, quit. The agent channel (P5) builds on it. An
//! answer with `"streaming": true` keeps the connection: the lines sent to its request's `stream` follow it, until the
//! client closes it or lazyrunner lets the stream go (an agent's `watch`).

use std::io;

use interprocess::local_socket::tokio::{Listener, Stream, prelude::*};
use interprocess::local_socket::{GenericFilePath, GenericNamespaced, ListenerOptions, Name};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

/// An answer with this set to true is followed by the lines sent to its request's `stream`.
pub const STREAMING: &str = "streaming";

/// A request from a client, with where to send the answer - and, after a streaming answer, the lines that follow it.
pub struct Request {
    pub body: Value,
    pub reply: oneshot::Sender<Value>,
    pub stream: mpsc::UnboundedSender<Value>,
}

fn socket_name(name: &str) -> io::Result<Name<'static>> {
    if GenericNamespaced::is_supported() {
        format!("lazyrunner-{name}").to_ns_name::<GenericNamespaced>()
    } else {
        std::env::temp_dir().join(format!("lazyrunner-{name}.sock")).to_fs_name::<GenericFilePath>()
    }
}

/// Takes the name, so a clash or a bad name is an error the caller sees before anything runs.
pub fn listen(name: &str) -> io::Result<Listener> {
    ListenerOptions::new().name(socket_name(name)?).try_overwrite(true).create_tokio()
}

/// Hands every request on `listener` to `requests` until that channel closes.
pub async fn serve(listener: Listener, requests: mpsc::UnboundedSender<Request>) {
    loop {
        let connection = match listener.accept().await {
            Ok(connection) => connection,
            Err(_) => {
                // One client failing to connect doesn't close the channel for the next.
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                continue;
            }
        };
        if requests.is_closed() {
            return;
        }
        let requests = requests.clone();
        tokio::spawn(async move {
            let _ = handle(connection, requests).await;
        });
    }
}

async fn handle(connection: Stream, requests: mpsc::UnboundedSender<Request>) -> io::Result<()> {
    let (reader, mut writer) = (&connection, &connection);
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let (stream, mut more) = mpsc::unbounded_channel();
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(body) => {
                let (reply, answer) = oneshot::channel();
                if requests.send(Request { body, reply, stream }).is_err() {
                    return Ok(());
                }
                answer.await.unwrap_or_else(|_| json!({ "ok": false, "error": "lazyrunner is closing" }))
            }
            Err(error) => json!({ "ok": false, "error": format!("not JSON: {error}") }),
        };
        writer.write_all(format!("{answer}\n").as_bytes()).await?;
        if answer[STREAMING] != true {
            continue;
        }
        // The client's own lines from now on only tell when it goes.
        loop {
            tokio::select! {
                line = more.recv() => match line {
                    Some(line) => writer.write_all(format!("{line}\n").as_bytes()).await?,
                    None => return Ok(()),
                },
                read = lines.next_line() => if !matches!(read, Ok(Some(_))) {
                    return Ok(());
                },
            }
        }
    }
    Ok(())
}

/// Sends one request to the lazyrunner listening on `name` and returns its answer.
pub async fn request(name: &str, body: &Value) -> io::Result<Value> {
    let connection = Stream::connect(socket_name(name)?).await?;
    let (reader, mut writer) = (&connection, &connection);
    writer.write_all(format!("{body}\n").as_bytes()).await?;
    let mut lines = BufReader::new(reader).lines();
    let line = lines.next_line().await?.ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "no answer"))?;
    serde_json::from_str(&line).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// Sends one request to the lazyrunner listening on `name` and hands `line` its answer, then each line that follows a
/// streaming answer - until `line` says stop (false), the stream ends or lazyrunner goes.
pub async fn stream(name: &str, body: &Value, mut line: impl FnMut(Value) -> bool) -> io::Result<()> {
    let connection = Stream::connect(socket_name(name)?).await?;
    let (reader, mut writer) = (&connection, &connection);
    writer.write_all(format!("{body}\n").as_bytes()).await?;
    let mut lines = BufReader::new(reader).lines();
    while let Some(text) = lines.next_line().await? {
        let value = serde_json::from_str(&text).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        if !line(value) {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_request_reaches_the_server_and_its_answer_comes_back() {
        let name = format!("test-{}", std::process::id());
        let (tx, mut rx) = mpsc::unbounded_channel();
        tokio::spawn(serve(listen(&name).unwrap(), tx));
        tokio::spawn(async move {
            while let Some(request) = rx.recv().await {
                let keys = request.body["keys"].as_str().unwrap_or_default().to_string();
                let _ = request.reply.send(json!({ "ok": true, "echo": keys }));
            }
        });
        let answer = request(&name, &json!({ "keys": "l z" })).await.unwrap();
        assert_eq!(answer, json!({ "ok": true, "echo": "l z" }));
        let next = request(&name, &json!({ "keys": "q" })).await.unwrap();
        assert_eq!(next["echo"], "q", "the next client is served too");
    }

    #[tokio::test]
    async fn a_streaming_answer_keeps_the_connection_for_the_lines_after_it() {
        let name = format!("test-stream-{}", std::process::id());
        let (tx, mut rx) = mpsc::unbounded_channel();
        tokio::spawn(serve(listen(&name).unwrap(), tx));
        tokio::spawn(async move {
            while let Some(request) = rx.recv().await {
                let streaming = request.body["watch"] == true;
                let _ = request.reply.send(json!({ "ok": true, STREAMING: streaming }));
                if streaming {
                    for at in 1..=2 {
                        let _ = request.stream.send(json!({ "event": at }));
                    }
                }
            }
        });
        let mut got = Vec::new();
        let body = json!({ "watch": true });
        let watched = stream(&name, &body, |line| {
            got.push(line);
            true
        });
        watched.await.unwrap();
        assert_eq!(got.len(), 3, "the answer, both lines, then the stream let go: {got:?}");
        assert_eq!(got[2], json!({ "event": 2 }));
        let plain = request(&name, &json!({ "watch": false })).await.unwrap();
        assert_eq!(plain[STREAMING], false, "an answer that doesn't stream is answered as before");
    }
}
