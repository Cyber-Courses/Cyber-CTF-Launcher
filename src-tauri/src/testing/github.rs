//! A scripted GitHub for the unit tests: a lab's files, served as GitHub serves them to the
//! launcher (its `isoloom.yml` raw, the whole folder as a tarball with one top folder), at any
//! repository and commit. The test thread's lab downloads go to it while it is kept.

use std::io::Write as _;

use super::http::{Http, Reply, Routes};
use crate::platform::config;

/// A scripted GitHub: the test thread's while kept.
pub struct Github {
    _http: Http,
}

impl Github {
    /// Serves the lab made of `files` (path, content) and points this test thread's downloads at it.
    pub async fn serve(files: &[(&str, &str)]) -> Self {
        let spec = files.iter().find(|(p, _)| *p == "isoloom.yml").map(|(_, c)| (*c).to_owned()).unwrap_or_default();
        let routes = Routes::new().under("/raw/", Reply::new(200, spec)).under("/", Reply::new(200, tarball(files)));
        let http = Http::serve(routes).await;
        config::set_test_github(Some(http.url().to_owned()));
        Github { _http: http }
    }
}

impl Drop for Github {
    fn drop(&mut self) {
        config::set_test_github(None);
    }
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
