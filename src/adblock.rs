//! A small built-in ad and tracker blocker.
//!
//! WebKit's native content-filter engine does the blocking. We hand it a
//! compact JSON ruleset once at startup and add the compiled filter to every
//! page view. Turning it off for a site is a session-only toggle, kept in
//! [`crate::browser::Shared`].
//!
//! The ruleset is deliberately small: it names the ad and analytics hosts that
//! cause the most noise, and hides the common empty ad slots they leave behind.
//! No subscriptions, no downloads, no lists to update.

use std::cell::Cell;
use std::ffi::CString;
use std::rc::Rc;

use gtk::glib;
use gtk::glib::object::ObjectType;
use webkit2gtk::{ffi, UserContentManager};

/// Hosts that serve advertising or track people across sites.
///
/// Matched on the resource URL's host and any of its subdomains, so
/// `ads.example.com` is covered by `example.com`.
const BLOCKED_HOSTS: &[&str] = &[
    // Ad networks and exchanges.
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "adservice.google.com",
    "adnxs.com",
    "adsrvr.org",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "adform.net",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "revcontent.com",
    "mgid.com",
    "propellerads.com",
    "popads.net",
    "zedo.com",
    "adroll.com",
    "amazon-adsystem.com",
    "media.net",
    "bidswitch.net",
    "33across.com",
    "sharethrough.com",
    "teads.tv",
    "yieldmo.com",
    "moatads.com",
    "advertising.com",
    "ads.yahoo.com",
    "adcolony.com",
    "applovin.com",
    "inmobi.com",
    "chartboost.com",
    // Analytics and cross-site tracking.
    "google-analytics.com",
    "googletagmanager.com",
    "connect.facebook.net",
    "hotjar.com",
    "mixpanel.com",
    "amplitude.com",
    "fullstory.com",
    "mouseflow.com",
    "crazyegg.com",
    "nr-data.net",
    "branch.io",
    "appsflyer.com",
    "adjust.com",
    "kochava.com",
    "demdex.net",
    "everesttech.net",
    "rlcdn.com",
    "agkn.com",
    "tapad.com",
    "crwdcntrl.net",
    "mathtag.com",
    "bluekai.com",
    "exelator.com",
    "adsymptotic.com",
    "doubleverify.com",
    "adsafeprotected.com",
    "permutive.com",
];

/// Cosmetic rules: hide ad slots that still appear after the network block.
const HIDDEN_SELECTORS: &str = concat!(
    ".ad,.ads,.ad-banner,.ad-container,.ad-slot,.ad-unit,.ad-wrapper,",
    ".advert,.advertisement,.advertising,.adsbygoogle,.sponsored,",
    ".sponsored-content,.promoted,",
    "[id^=\"div-gpt-ad\"],[id^=\"google_ads\"],[id^=\"ad-slot\"],",
    "[class^=\"ad-slot\"],[class^=\"advert\"]"
);

thread_local! {
    /// The compiled ruleset, shared by every page view. Owned for the life of
    /// the process: the filter is cheap and rebuilding it is pointless.
    static FILTER: Cell<Option<*mut ffi::WebKitUserContentFilter>> = const { Cell::new(None) };
}

/// Build the ruleset and hand it to WebKit.
///
/// WebKit compiles filters asynchronously, so this pumps the main context
/// briefly until the compile finishes. The ruleset is small enough that this
/// takes well under a millisecond; the loop is bounded anyway so a failure can
/// never hang startup.
pub fn compile() {
    let Some(dir) = dirs::data_dir().map(|dir| dir.join("quakon").join("filters")) else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let (Ok(path), Ok(identifier)) = (
        CString::new(dir.to_string_lossy().as_bytes()),
        CString::new("quakon-adblock"),
    ) else {
        return;
    };

    let json = rules_json();
    let done = Rc::new(Cell::new(false));
    let flag: *mut Rc<Cell<bool>> = Box::into_raw(Box::new(Rc::clone(&done)));

    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(path.as_ptr());
        if store.is_null() {
            return;
        }
        let bytes = glib::ffi::g_bytes_new(json.as_ptr().cast(), json.len());
        ffi::webkit_user_content_filter_store_save(
            store,
            identifier.as_ptr(),
            bytes,
            std::ptr::null_mut(),
            Some(on_compiled),
            flag.cast(),
        );
        glib::ffi::g_bytes_unref(bytes);
        // Deliberately not unreffed: the store outlives this call and the
        // process has exactly one.
    }

    let context = glib::MainContext::default();
    let mut spins = 0;
    while !done.get() && spins < 2_000 {
        while context.pending() {
            context.iteration(false);
        }
        if done.get() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
        spins += 1;
    }
}

/// WebKit's completion callback: keep the compiled filter, or log the reason.
unsafe extern "C" fn on_compiled(
    source: *mut glib::gobject_ffi::GObject,
    result: *mut gtk::gio::ffi::GAsyncResult,
    user_data: glib::ffi::gpointer,
) {
    let done = Box::from_raw(user_data as *mut Rc<Cell<bool>>);
    let mut error: *mut glib::ffi::GError = std::ptr::null_mut();

    let filter = ffi::webkit_user_content_filter_store_save_finish(
        source.cast::<ffi::WebKitUserContentFilterStore>(),
        result,
        &mut error,
    );

    if !error.is_null() {
        let message = std::ffi::CStr::from_ptr((*error).message)
            .to_string_lossy()
            .into_owned();
        log::warn!("Ad blocker ruleset rejected: {message}");
        glib::ffi::g_error_free(error);
    } else if !filter.is_null() {
        FILTER.with(|slot| slot.set(Some(filter)));
    }

    done.set(true);
}

/// Apply the ruleset to one page view.
///
/// Replaces any filters already attached, so calling it again after the
/// user re-enables blocking is safe and never stacks duplicates.
pub fn apply(manager: &UserContentManager) {
    let Some(filter) = FILTER.with(Cell::get) else { return };
    let ptr = manager.as_ptr();
    unsafe {
        ffi::webkit_user_content_manager_remove_all_filters(ptr);
        ffi::webkit_user_content_manager_add_filter(ptr, filter);
    }
}

/// Detach the ruleset from one page view, for a site the user unblocked.
pub fn suspend(manager: &UserContentManager) {
    unsafe {
        ffi::webkit_user_content_manager_remove_all_filters(manager.as_ptr());
    }
}

/// Was a usable ruleset compiled? Used by the UI to keep the icon honest.
pub fn is_ready() -> bool {
    FILTER.with(|slot| slot.get().is_some())
}

/// The content-filter JSON for [`BLOCKED_HOSTS`] plus the cosmetic rules.
///
/// WebKit's content-filter engine supports only a small regex dialect: it has
/// no disjunction (`|`), so "host followed by `/`, `:`, or end of URL" has to
/// be written as two rules rather than one alternation.
fn rules_json() -> String {
    let mut rules: Vec<String> = Vec::with_capacity(BLOCKED_HOSTS.len() * 2 + 1);

    for host in BLOCKED_HOSTS {
        // JSON needs the regex's backslash escaped, so a literal `\.` in the
        // pattern is written `\\.` in the JSON source.
        let host = host.replace('.', "\\\\.");
        for suffix in ["[/:]", "$"] {
            rules.push(format!(
                r#"{{"trigger":{{"url-filter":"^https?://([a-z0-9-]+\\.)*{host}{suffix}"}},"action":{{"type":"block"}}}}"#
            ));
        }
    }

    rules.push(format!(
        r#"{{"trigger":{{"url-filter":".*"}},"action":{{"type":"css-display-none","selector":"{selector}"}}}}"#,
        selector = json_escape(HIDDEN_SELECTORS)
    ));

    format!("[{}]", rules.join(","))
}

/// Escape a string for use inside a JSON string literal.
///
/// The cosmetic selectors contain `"` characters, which would otherwise end
/// the JSON string early and make WebKit reject the whole ruleset.
fn json_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 8);
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ruleset_is_valid_json() {
        let json = rules_json();
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
        let rules = parsed.as_array().expect("an array of rules");
        // Two host rules (path and end-of-URL) per host, plus the cosmetic one.
        assert_eq!(rules.len(), BLOCKED_HOSTS.len() * 2 + 1);
    }

    #[test]
    fn rules_block_the_host_and_its_subdomains() {
        let json = rules_json();
        // In the JSON source the regex `\.` is written `\\.`.
        assert!(json.contains(r"^https?://([a-z0-9-]+\\.)*doubleclick\\.net[/:]"));
        // The dot is escaped, so "doubleclickXnet" cannot match.
        assert!(!json.contains(r"doubleclick.net"));
    }

    #[test]
    fn rules_avoid_unsupported_regex_features() {
        // WebKit's content-filter engine rejects `|` in url-filter patterns.
        let json: serde_json::Value = serde_json::from_str(&rules_json()).expect("valid JSON");
        for rule in json.as_array().expect("array") {
            let filter = rule["trigger"]["url-filter"].as_str().expect("a filter");
            assert!(!filter.contains('|'), "disjunction in {filter}");
        }
    }

    #[test]
    fn ruleset_includes_cosmetic_hiding() {
        assert!(rules_json().contains(r#""type":"css-display-none""#));
    }

    #[test]
    fn every_host_is_unique() {
        let mut hosts = BLOCKED_HOSTS.to_vec();
        hosts.sort_unstable();
        hosts.dedup();
        assert_eq!(hosts.len(), BLOCKED_HOSTS.len());
    }
}
