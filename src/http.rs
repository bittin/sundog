//! The HTTP transport that providers send their requests through.
//!
//! A provider never calls the HTTP crate itself: it asks a `Transport` for
//! one answer at a time. The applet uses `RealTransport`; the tests give the
//! provider a transport that serves recorded answers from `tests/data/`, so
//! that no test reaches the network.

use crate::time::Time;
use std::time::Duration;
use ureq::config::{AutoHeaderValue, Config};

/// The headers of an answer that a provider or the cache may read. Every
/// other header is dropped when the answer arrives, so that nothing else
/// can change what is kept or written to disk.
pub const KEPT_HEADERS: [&str; 7] = [
    "content-type",
    "date",
    "last-modified",
    "cache-control",
    "expires",
    "retry-after",
    "location",
];

/// The User-Agent of every request of the applet, naming the application
/// and where to reach its authors, as the weather service asks every
/// client to do.
pub const USER_AGENT: &str = concat!(
    "sundog/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/elalonde/sundog)"
);

/// A connection that is not made within this time fails the request.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The whole answer, body included, has to arrive within this time of the
/// request's start, so that a server that sends slowly cannot hold a round
/// open.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);

/// An idle connection is closed after this time. A round reuses the
/// connection of the request before it, but a round minutes later opens a
/// new one, resolving the name again, so that a network that changed after
/// a resume is used at once.
const IDLE_TIMEOUT: Duration = Duration::from_secs(30);

/// The largest body that is read. The largest answer a provider asks for is
/// a few hundred kilobytes; a body above this is refused rather than read
/// into memory.
const BODY_LIMIT: u64 = 16 * 1024 * 1024;

/// One answer as it arrived: any status, including a redirect, which the
/// transport never follows.
#[derive(Clone, Debug, PartialEq)]
pub struct Response {
    pub status: u16,
    /// The headers of `KEPT_HEADERS` that the answer had, with lower-case
    /// names, in the order of that list.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// When the answer arrived.
    pub received_at: Time,
}

impl Response {
    /// The value of a header, by its lower-case name.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Why a request gave no answer. The text is for the log only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// No answer arrived: no connection, no name resolution, a TLS failure,
    /// a timeout, or a connection that broke before the body was complete.
    Network(String),
    /// An answer arrived, but its body was larger than the transport reads.
    TooLarge,
}

/// Sends one `GET` request and gives its answer.
pub trait Transport: Send + Sync {
    /// Asks for `url` with exactly the given headers.
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError>;
}

/// The settings of the HTTP client. Each one is set here rather than left to
/// the crate's default, because a later version of the crate may change a
/// default:
///
/// - redirects are never followed, so that the provider sees each one and
///   can refuse a redirect to another server;
/// - a status that is not a success is an answer, not an error, since the
///   provider reads the status itself;
/// - the client adds no `User-Agent`, `Accept` or `Accept-Encoding` of its
///   own: the provider sends the headers it means to send, and nothing else
///   identifies the user;
/// - the proxy comes from `HTTPS_PROXY`, `HTTP_PROXY`, `ALL_PROXY` and
///   `NO_PROXY` of the environment, in upper or lower case;
/// - certificates are checked against the root store of the TLS crate.
pub fn client_config() -> Config {
    Config::builder()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(ANSWER_TIMEOUT))
        .max_idle_age(IDLE_TIMEOUT)
        .proxy(ureq::Proxy::try_from_env())
        .user_agent(AutoHeaderValue::None)
        .accept(AutoHeaderValue::None)
        .accept_encoding(AutoHeaderValue::None)
        .build()
}

/// The transport of the applet: one HTTP client, built once and shared by
/// every request so that a round reuses its connection.
pub struct RealTransport {
    agent: ureq::Agent,
}

impl RealTransport {
    pub fn new() -> RealTransport {
        RealTransport {
            agent: client_config().new_agent(),
        }
    }
}

impl Transport for RealTransport {
    fn get(&self, url: &str, headers: &[(&str, &str)]) -> Result<Response, TransportError> {
        let mut request = self.agent.get(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut answer = request.call().map_err(network)?;
        let status = answer.status().as_u16();
        let kept = KEPT_HEADERS
            .iter()
            .filter_map(|name| {
                let value = answer.headers().get(*name)?.to_str().ok()?;
                Some((name.to_string(), value.to_owned()))
            })
            .collect();
        let body = read_body(answer.body_mut())?;
        Ok(Response {
            status,
            headers: kept,
            body,
            received_at: Time::now(),
        })
    }
}

/// Reads a whole body, up to `BODY_LIMIT` bytes. A larger body is refused
/// as soon as the limit is passed, without reading the rest into memory.
fn read_body(body: &mut ureq::Body) -> Result<Vec<u8>, TransportError> {
    body.with_config()
        .limit(BODY_LIMIT)
        .read_to_vec()
        .map_err(|e| match e {
            ureq::Error::BodyExceedsLimit(_) => TransportError::TooLarge,
            other => network(other),
        })
}

fn network(error: ureq::Error) -> TransportError {
    TransportError::Network(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The client that the applet's transport builds is read back without a
    // connection: each setting has the value that the comment of
    // client_config gives, and none is left at the crate's default.
    #[test]
    fn the_real_client_follows_no_redirect_and_has_the_timeouts_proxy_and_checks() {
        let transport = RealTransport::new();
        let config = transport.agent.config();

        assert_eq!(config.max_redirects(), 0);
        assert!(!config.http_status_as_error());

        let timeouts = config.timeouts();
        assert_eq!(timeouts.connect, Some(Duration::from_secs(10)));
        assert_eq!(timeouts.global, Some(Duration::from_secs(30)));
        assert_eq!(config.max_idle_age(), Duration::from_secs(30));

        assert!(matches!(config.user_agent(), AutoHeaderValue::None));
        assert!(matches!(config.accept(), AutoHeaderValue::None));
        assert!(matches!(config.accept_encoding(), AutoHeaderValue::None));

        // The proxy is the one that the environment names; make check runs
        // the tests with every proxy variable set, so this compares a real
        // proxy there.
        let proxy =
            |p: Option<&ureq::Proxy>| p.map(|p| (p.protocol(), p.host().to_owned(), p.port()));
        assert_eq!(
            proxy(config.proxy()),
            proxy(ureq::Proxy::try_from_env().as_ref())
        );

        assert!(!config.tls_config().disable_verification());
    }

    // The body reader of the applet's transport, fed bytes made in memory
    // with no connection, reads a body of exactly 16 MiB whole, and
    // refuses one byte more as too large rather than as a network failure.
    #[test]
    fn the_real_body_reader_reads_16_mib_and_refuses_one_byte_more() {
        let limit = 16 * 1024 * 1024;
        let mut fits = ureq::Body::builder().data(vec![b' '; limit]);
        assert_eq!(read_body(&mut fits).map(|b| b.len()), Ok(limit));

        let mut over = ureq::Body::builder().data(vec![b' '; limit + 1]);
        assert_eq!(read_body(&mut over), Err(TransportError::TooLarge));
    }
}
