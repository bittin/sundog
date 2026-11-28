//! Opening a web address in the user's browser from the popup.
//!
//! The applet ships as a Flatpak, where the desktop portal is the way out
//! of the sandbox, so the portal's OpenURI call is the one opener: no
//! other program is tried when it fails.

use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// What an opener gives: nothing when the address was handed on, else
/// what went wrong, for the log.
pub type Opening = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;

/// A way to open an address. The applet keeps one, so that the tests hand
/// it an opener of their own and never open a real link.
pub type Opener = fn(String) -> Opening;

/// How long the portal has to answer. A portal that hangs would otherwise
/// keep the task waiting for ever, with nothing in the log.
#[cfg_attr(test, allow(dead_code))]
const PORTAL_WAIT: Duration = Duration::from_secs(10);

/// Asks the desktop portal to open `address` in the browser.
// The tests never reach the real portal, so in a test build nothing calls
// this.
#[cfg_attr(test, allow(dead_code))]
pub fn through_portal(address: String) -> Opening {
    Box::pin(async move {
        let call = async {
            let uri = ashpd::Uri::parse(&address).map_err(|e| e.to_string())?;
            let request = ashpd::desktop::open_uri::OpenFileRequest::default()
                .send_uri(&uri)
                .await
                .map_err(|e| e.to_string())?;
            request.response().map_err(|e| e.to_string())
        };
        match tokio::time::timeout(PORTAL_WAIT, call).await {
            Ok(result) => result,
            Err(_) => Err(format!(
                "no answer from the portal within {} s",
                PORTAL_WAIT.as_secs()
            )),
        }
    })
}
