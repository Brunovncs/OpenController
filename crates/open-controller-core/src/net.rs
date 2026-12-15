//! Requests over HTTPS. `curl` makes them: it ships with Windows 10 and later, macOS and every
//! desktop Linux, so no TLS stack is built in. A failure comes back as a [`NetError`], a kind the
//! window can say in the user's language; curl's own words go to the log only.

use crate::i18n::{Text, fill};
use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};

/// Why a request failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetError {
    /// No connection: the name did not resolve or nothing answered.
    Offline,
    Timeout,
    /// The server turned the request away for coming too often.
    RateLimited,
    /// The server answered with this HTTP status.
    Http(u16),
    /// What arrived is not what was published: a checksum that does not match.
    Integrity,
    /// Anything else, as curl or the system said it, for the log.
    Other(String),
}

impl NetError {
    /// What went wrong, in the user's language, as a clause that goes into a sentence.
    pub fn message(&self, text: &Text) -> String {
        let t = text.errors;
        match self {
            NetError::Offline => t.offline.into(),
            NetError::Timeout => t.timeout.into(),
            NetError::RateLimited => t.rate_limited.into(),
            NetError::Http(code) => fill(t.http, code),
            NetError::Integrity => t.integrity.into(),
            NetError::Other(_) => t.network.into(),
        }
    }
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            NetError::Offline => f.write_str("offline"),
            NetError::Timeout => f.write_str("timed out"),
            NetError::RateLimited => f.write_str("rate limited"),
            NetError::Http(code) => write!(f, "HTTP {code}"),
            NetError::Integrity => f.write_str("the checksum does not match"),
            NetError::Other(e) => f.write_str(e),
        }
    }
}

/// How long a request may take.
#[derive(Clone, Copy, Debug)]
pub enum Timing {
    /// For small answers: all of it within 20 seconds.
    Quick,
    /// For a download, which takes minutes on a slow connection: given up on only when it stalls.
    Long,
}

/// What a request that succeeded brought.
#[derive(Debug)]
pub struct Response {
    pub body: Vec<u8>,
}

/// One request, made with [`Request::send`].
pub struct Request {
    url: String,
    args: Vec<OsString>,
    body: Option<Vec<u8>>,
    /// Whether the body of an error answer is read, to tell why it was refused.
    error_body: bool,
}

impl Request {
    /// A GET that follows redirects, over HTTPS only.
    pub fn get(url: &str) -> Request {
        Request::new(url, &[]).follow()
    }

    /// The headers only, without following a redirect, to read where it goes.
    pub fn head(url: &str) -> Request {
        Request::new(url, &["--head"])
    }

    /// Follows redirects, over HTTPS only.
    pub fn follow(mut self) -> Request {
        self.args(&["--location", "--proto-redir", "=https"]);
        self
    }

    /// A POST of `body` as JSON. An error answer's body is read for why it was refused.
    pub fn post_json(url: &str, body: Vec<u8>) -> Request {
        let mut r = Request::new(url, &["--request", "POST", "--header", "Content-Type: application/json", "--data-binary", "@-"]);
        r.body = Some(body);
        r.error_body = true;
        r
    }

    fn new(url: &str, args: &[&str]) -> Request {
        let mut r = Request { url: url.to_string(), args: Vec::new(), body: None, error_body: false };
        r.args(&["--silent", "--show-error", "--proto", "=https", "--user-agent", "open-controller"]).args(args);
        r
    }

    fn args(&mut self, args: &[&str]) -> &mut Request {
        self.args.extend(args.iter().map(OsString::from));
        self
    }

    pub fn header(mut self, header: &str) -> Request {
        self.args(&["--header", header]);
        self
    }

    pub fn user_agent(mut self, agent: &str) -> Request {
        self.args(&["--user-agent", agent]);
        self
    }

    pub fn timing(mut self, timing: Timing) -> Request {
        match timing {
            Timing::Quick => self.args(&["--max-time", "20"]),
            Timing::Long => self.args(&["--connect-timeout", "15", "--speed-limit", "1024", "--speed-time", "30", "--retry", "2"]),
        };
        self
    }

    /// The body written to `file` rather than kept in memory.
    pub fn output(mut self, file: &Path) -> Request {
        self.args(&["--output"]);
        self.args.push(file.as_os_str().to_owned());
        self
    }

    /// Makes the request, blocking until it is done.
    pub fn send(self) -> Result<Response, NetError> {
        let mut cmd = curl();
        cmd.args(&self.args)
            .arg(if self.error_body { "--fail-with-body" } else { "--fail" })
            .arg(&self.url)
            .stdin(if self.body.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let result = run(cmd, self.body.as_deref());
        if let Err(e) = &result {
            crate::oc_log!("{}: {e}", without_query(&self.url));
        }
        result
    }
}

fn run(mut cmd: Command, body: Option<&[u8]>) -> Result<Response, NetError> {
    use std::io::Write;
    let mut child = cmd.spawn().map_err(|e| NetError::Other(format!("could not run curl: {e}")))?;
    if let (Some(body), Some(mut stdin)) = (body, child.stdin.take()) {
        // A curl that already gave up closes its input; its exit code says why.
        let _ = stdin.write_all(body);
    }
    let out = child.wait_with_output().map_err(|e| NetError::Other(e.to_string()))?;
    match out.status.code() {
        Some(0) => Ok(Response { body: out.stdout }),
        code => Err(classify(code, &out.stdout, &String::from_utf8_lossy(&out.stderr))),
    }
}

/// The HTTP status in curl's message for a refusal, "The requested URL returned error: 404".
/// Not asked for with `--write-out`: it makes curl read the site's certificate, and the 8.8.0 some
/// Windows come with ends with code 43 on one signed with ECDSA, as GitHub's is.
fn refused_with(stderr: &str) -> Option<u16> {
    let (_, after) = stderr.rsplit_once("returned error: ")?;
    after.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

/// The kind of failure, from curl's exit code (see its man page), its message and, for a
/// refusal, the server's answer.
fn classify(code: Option<i32>, body: &[u8], stderr: &str) -> NetError {
    let status = refused_with(stderr);
    match code {
        // Proxy or host not resolved, or nothing listening.
        Some(5..=7) => NetError::Offline,
        Some(28) => NetError::Timeout,
        Some(22) if status == Some(429) || String::from_utf8_lossy(body).contains("\"rate\"") => NetError::RateLimited,
        _ => match (code, status) {
            (Some(22), Some(status)) => NetError::Http(status),
            _ => NetError::Other(match stderr.trim() {
                "" => format!("curl ended with {code:?}"),
                e => e.to_string(),
            }),
        },
    }
}

/// A URL for the log, without a query that could carry something private.
fn without_query(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

/// The `curl` that comes with the system: on Windows from `System32`, so another one earlier in
/// the search path is not used.
fn curl() -> Command {
    #[cfg(windows)]
    {
        crate::proc::hidden(crate::proc::system32("curl.exe"))
    }
    #[cfg(not(windows))]
    {
        crate::proc::hidden("curl")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_comes_from_curls_message() {
        assert_eq!(refused_with("curl: (22) The requested URL returned error: 404\r\n"), Some(404));
        assert_eq!(refused_with("curl: (22) The requested URL returned error: 503 Service Unavailable"), Some(503));
        assert_eq!(refused_with("curl: (43) A libcurl function was given a bad argument"), None);
        assert_eq!(refused_with(""), None);
    }

    #[test]
    fn failures_have_kinds() {
        let refused = |status: u16| format!("curl: (22) The requested URL returned error: {status}\n");
        assert_eq!(classify(Some(6), b"", "Could not resolve host: api.github.com"), NetError::Offline);
        assert_eq!(classify(Some(7), b"", "Failed to connect"), NetError::Offline);
        assert_eq!(classify(Some(28), b"", "Operation timed out"), NetError::Timeout);
        assert_eq!(classify(Some(22), b"", &refused(404)), NetError::Http(404));
        assert_eq!(classify(Some(22), b"", &refused(429)), NetError::RateLimited);
        assert_eq!(classify(Some(22), br#"{"error":"rate"}"#, &refused(400)), NetError::RateLimited, "the site's own word");
        assert_eq!(classify(Some(35), b"", " SSL connect error \n"), NetError::Other("SSL connect error".into()));
        assert_eq!(classify(None, b"", ""), NetError::Other("curl ended with None".into()));
    }

    #[test]
    fn every_kind_has_words_in_every_language() {
        let kinds = [
            NetError::Offline,
            NetError::Timeout,
            NetError::RateLimited,
            NetError::Http(503),
            NetError::Integrity,
            NetError::Other("SSL connect error".into()),
        ];
        for text in [&crate::i18n::EN, &crate::i18n::PT, &crate::i18n::ZH] {
            for k in &kinds {
                let m = k.message(text);
                assert!(!m.is_empty() && !m.contains("{}") && !m.contains("SSL"), "{m}");
            }
            assert!(NetError::Http(503).message(text).contains("503"));
        }
    }

    #[test]
    fn urls_are_logged_without_their_query() {
        assert_eq!(without_query("https://example.com/a?token=x"), "https://example.com/a");
        assert_eq!(without_query("https://example.com/a"), "https://example.com/a");
    }
}
