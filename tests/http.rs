use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

struct Server {
    child: Child,
    port: u16,
    directory: PathBuf,
}

impl Server {
    fn start() -> Self {
        Self::start_with_env("")
    }

    fn start_with_env(contents: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let directory =
            std::env::temp_dir().join(format!("office2pdf-test-{}-{port}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        std::fs::write(directory.join(".env"), contents).unwrap();
        let child = Command::new(env!("CARGO_BIN_EXE_office2pdf-api"))
            .env("PORT", port.to_string())
            .env_remove("MAX_UPLOAD_MIB")
            .current_dir(&directory)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let server = Self {
            child,
            port,
            directory,
        };
        let deadline = Instant::now() + Duration::from_secs(10);
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < deadline, "server failed to start");
            thread::sleep(Duration::from_millis(20));
        }
        server
    }

    fn connect(&self) -> TcpStream {
        let stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(40)))
            .unwrap();
        stream
            .set_write_timeout(Some(Duration::from_secs(40)))
            .unwrap();
        stream
    }

    fn request(&self, query: &str, body: &[u8]) -> Vec<u8> {
        let mut stream = self.connect();
        write!(stream, "POST /convert{query} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary=testboundary\r\nContent-Length: {}\r\n\r\n", body.len()).unwrap();
        // The server may reject a large request before receiving its entire body.
        let _ = stream.write_all(body);
        let mut response = Vec::new();
        stream.read_to_end(&mut response).unwrap();
        response
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        std::fs::remove_dir_all(&self.directory).unwrap();
    }
}

fn upload(filename: &str, content: &[u8]) -> Vec<u8> {
    let mut body = format!("--testboundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
    body.extend_from_slice(content);
    body.extend_from_slice(b"\r\n--testboundary--\r\n");
    body
}

fn status(response: &[u8]) -> u16 {
    let line = response.split(|b| *b == b'\n').next().unwrap();
    std::str::from_utf8(line)
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap()
}

#[test]
fn http_conversion_and_input_errors() {
    let server = Server::start();
    for (name, bytes) in [
        (
            "sample.docx",
            include_bytes!("../examples/sample.docx").as_slice(),
        ),
        (
            "sample.xlsx",
            include_bytes!("fixtures/sample.xlsx").as_slice(),
        ),
        (
            "sample.pptx",
            include_bytes!("fixtures/sample.pptx").as_slice(),
        ),
    ] {
        let response = server.request("", &upload(name, bytes));
        assert_eq!(
            status(&response),
            200,
            "{name}: {}",
            String::from_utf8_lossy(&response[..response.len().min(500)])
        );
        assert!(
            response.windows(5).any(|w| w == b"%PDF-"),
            "{name} did not return PDF"
        );
    }
    assert_eq!(status(&server.request("", b"--testboundary--\r\n")), 400);
    assert_eq!(status(&server.request("", &upload("empty.docx", b""))), 400);
    assert_eq!(
        status(&server.request("", &upload("file.pdf", b"test"))),
        415
    );
    assert_eq!(
        status(&server.request("", &upload("bad.docx", b"not a docx"))),
        422
    );
    assert_eq!(
        status(&server.request("?paper=invalid", &upload("a.docx", b"test"))),
        400
    );
    assert_eq!(
        status(&server.request("?landscape=maybe", &upload("a.docx", b"test"))),
        400
    );
    let under_limit = upload("invalid.docx", &vec![b'x'; 1024 * 1024]);
    assert_eq!(status(&server.request("", &under_limit)), 422);
    let oversized = upload("large.docx", &vec![b'x'; 10 * 1024 * 1024]);
    assert_eq!(status(&server.request("", &oversized)), 413);
}

#[test]
fn stalled_upload_times_out_and_releases_capacity() {
    let server = Server::start();
    let mut stalled = Vec::new();
    for _ in 0..4 {
        let mut stream = server.connect();
        write!(stream, "POST /convert HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nContent-Type: multipart/form-data; boundary=testboundary\r\nContent-Length: 1000\r\n\r\n--testboundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"slow.docx\"\r\n\r\n").unwrap();
        stalled.push(stream);
    }
    let mut timed_out = 0;
    for mut stream in stalled {
        let mut response = Vec::new();
        stream
            .read_to_end(&mut response)
            .expect("stalled upload must receive a response");
        match status(&response) {
            408 => timed_out += 1,
            503 => (),
            other => panic!("unexpected status {other}"),
        }
    }
    assert!(timed_out > 0);
    assert_eq!(
        status(&server.request("", &upload("bad.docx", b"invalid"))),
        422
    );
}

#[test]
fn env_file_configures_upload_limit() {
    let server = Server::start_with_env("MAX_UPLOAD_MIB=1\n");
    let oversized = upload("large.docx", &vec![b'x'; 1024 * 1024]);
    assert_eq!(status(&server.request("", &oversized)), 413);
}

#[test]
fn upload_limit_counts_fields_after_the_file() {
    let server = Server::start();
    let mut body = b"--testboundary\r\nContent-Disposition: form-data; name=\"file\"; filename=\"bad.docx\"\r\n\r\nbad\r\n--testboundary\r\nContent-Disposition: form-data; name=\"extra\"\r\n\r\n".to_vec();
    body.extend(vec![b'x'; 10 * 1024 * 1024]);
    body.extend_from_slice(b"\r\n--testboundary--\r\n");
    assert_eq!(status(&server.request("", &body)), 413);
}
