//! A scripted GitHub for the unit tests: a lab's files, served as GitHub serves them to the
//! launcher (its `isoloom.yml` raw, the whole folder as a tarball with one top folder), at any
//! repository and commit. The test thread's lab downloads go to it while it is kept.

use std::io::Write as _;
use std::sync::Arc;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

use crate::platform::config;

/// A scripted GitHub: the test thread's while kept.
pub struct Github;

impl Github {
    /// Serves the lab made of `files` (path, content) and points this test thread's downloads at it.
    pub async fn serve(files: &[(&str, &str)]) -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        config::set_test_github(Some(format!("http://{}", listener.local_addr().unwrap())));
        let spec = files.iter().find(|(p, _)| *p == "isoloom.yml").map(|(_, c)| (*c).to_owned()).unwrap_or_default();
        let tarball = Arc::new(tarball(files));
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let path = request_path(&mut stream).await;
                let body: Vec<u8> = if path.starts_with("/raw/") { spec.clone().into_bytes() } else { tarball.to_vec() };
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            }
        });
        Github
    }
}

impl Drop for Github {
    fn drop(&mut self) {
        config::set_test_github(None);
    }
}

/// A request's path, its head read to its empty line.
async fn request_path(stream: &mut tokio::net::TcpStream) -> String {
    let mut reader = tokio::io::BufReader::new(stream);
    let (mut first, mut line) = (String::new(), String::new());
    reader.read_line(&mut first).await.unwrap_or(0);
    while reader.read_line(&mut line).await.unwrap_or(0) > 2 {
        line.clear();
    }
    first.split_whitespace().nth(1).unwrap_or_default().to_owned()
}

/// `files` as GitHub's tarball of them: gzipped, under one top folder.
fn tarball(files: &[(&str, &str)]) -> Vec<u8> {
    let mut tar = tar::Builder::new(Vec::new());
    for (path, content) in files {
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        tar.append_data(&mut header, format!("lab-0123456/{path}"), content.as_bytes()).unwrap();
    }
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&tar.into_inner().unwrap()).unwrap();
    gz.finish().unwrap()
}
