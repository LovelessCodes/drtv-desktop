//! dr.dk's front page, which is a *different page* from the television one.
//!
//! DR publishes the front page twice, per device: the HbbTV bundle reads
//! `prod95.dr-massive.com` with `device=hbbtv`, and `www.dr.dk/drtv` reads
//! `api.drtv-platform.dr.dk` with `device=web`. The routes and the shapes are the same — they are one
//! service — but the CMS composes each edition separately, so the same row name is a different list
//! on each side (`Nye programmer` is `559086` on television and `cda0b411…` on web, with different
//! members) and each side has its own copy of today's hero.
//!
//! **Neither base URL is discovered.** Each client's build carries its own: the site's markup sets
//! `env.CLIENT_SERVICE_URL`, the bundle's `curEnv` names the television host. Nothing is asked, so
//! nothing can be asked wrong.
//!
//! What is *not* the same: the order and membership of the rows, because only the site's rendered
//! markup carries its full composition. `/page?sub=Registered` on the web service answers nine
//! entries and none of them is `Nye programmer`; the site's page ships thirty-nine. So the
//! composition is read out of the markup and the rows themselves out of the service — which is also
//! why every item is matched back to a numeric id, the only id the television service speaks.

use serde_json::Value;

use crate::api;

/// The page a viewer compares this app against.
pub const SITE: &str = "https://www.dr.dk/drtv";

/// The service the site's own build names in `env.CLIENT_SERVICE_URL`.
pub const WEB_API: &str = "https://api.drtv-platform.dr.dk/api";

/// [`WEB_API`] unless `DRTV_WEB_API` names another server.
pub fn web_api_base() -> String {
    crate::base(WEB_API, "DRTV_WEB_API")
}

/// The site's own parameters. `device=web` is what makes the service compose the web edition; the
/// `ff` list is shorter than the television one because the web client carries no `sv2`/`dpl`/`cd`.
const PARAMS: &str =
    "device=web&distributor=primary&ff=idp%2Cldp%2Crpt&geoLocation=dk&lang=da&segments=drtv";

/// A desktop browser, because that is the client this reads as.
const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// How many items of a row to ask for. Same reasoning as [`api::lists`]: a row scrolls sideways, so
/// the whole list is the only honest answer, and the service has no cap here.
const WHOLE_LIST: usize = 500;

/// The site's front page, in the site's order.
pub fn page() -> Option<api::Page> {
    let html = site_html()?;
    let entries = entries(&html)?;
    Some(api::Page { title: String::new(), path: "/".to_string(), entries })
}

/// The site's markup. 500 kB of it, most of which is not this function's business.
fn site_html() -> Option<String> {
    let headers = vec![
        format!("User-Agent: {UA}"),
        "Accept: text/html,application/xhtml+xml".to_string(),
        "Accept-Language: da-DK,da;q=0.9".to_string(),
    ];
    let resp = drtv_net::get(SITE, &headers).ok()?;
    if !resp.ok() {
        return None;
    }
    resp.text()
}

/// The entries array out of the page's markup.
///
/// There is no JSON endpoint for this order — measured, not assumed: `/page` at `device=web` answers
/// nine entries with or without `sub=Registered`, and `Nye programmer` is not one of them. The
/// rendered page carries thirty-nine, which is why this reads the markup and nothing else does.
///
/// Several `"entries":[` appear in a page this size (Next.js ships more than one blob), so every
/// candidate is parsed and the longest one that is a list of entries wins. A page whose markup moved
/// answers `None`, and the caller falls back to the television page rather than to a blank screen.
fn entries(html: &str) -> Option<Vec<api::Entry>> {
    let mut best: Option<Vec<api::Entry>> = None;
    for (at, _) in html.match_indices("\"entries\":") {
        let Some(array) = array_at(html, at + "\"entries\":".len()) else {
            continue;
        };
        let Ok(parsed) = serde_json::from_str::<Vec<api::Entry>>(array) else {
            continue;
        };
        if best.as_ref().is_none_or(|current| parsed.len() > current.len()) {
            best = Some(parsed);
        }
    }
    best.filter(|entries| !entries.is_empty())
}

/// The balanced `[…]` that starts at or after `from`, as a slice of the same text. String-aware, so a
/// `]` inside a description cannot end the array early.
fn array_at(text: &str, from: usize) -> Option<&str> {
    let start = from + text[from..].find('[')?;
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, byte) in text[start..].bytes().enumerate() {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start..start + offset + 1]);
                }
            }
            _ => {}
        }
    }
    None
}

/// One round trip for several web lists at once, in the shape [`api::lists`] uses.
///
/// Every item is matched back to the numeric id the television service speaks — the web service
/// answers UUIDs, and `/items/{uuid}` on the television host is a 404. The id lives in the item's own
/// `path`: `/program/8-stadier-til-et-drab_633648`, `/saeson/det-blir-i-barbershoppen_631638`.
pub fn lists(ids: &[String]) -> Vec<api::List> {
    let ids: Vec<&str> = ids.iter().map(String::as_str).filter(|id| !id.is_empty()).collect();
    if ids.is_empty() {
        return Vec::new();
    }
    let ids_ = ids.iter().map(|id| format!("{id}%7Cpage_size%3D{WHOLE_LIST}")).collect::<Vec<_>>();
    let url = format!("{}/lists?{PARAMS}&ids={}", web_api_base(), ids_.join("%2C"));
    let headers = vec![
        format!("User-Agent: {UA}"),
        "Origin: https://www.dr.dk".to_string(),
        "Referer: https://www.dr.dk/drtv/".to_string(),
        "Accept: application/json".to_string(),
    ];
    let Ok(resp) = drtv_net::get(&url, &headers) else {
        return Vec::new();
    };
    if !resp.ok() {
        return Vec::new();
    }
    let Some(body) = resp.text() else {
        return Vec::new();
    };
    let Ok(Value::Array(lists)) = serde_json::from_str::<Value>(&body) else {
        return Vec::new();
    };
    lists.into_iter().filter_map(television_list).collect()
}

/// One web list, with its items put into the shape the television service answers with.
fn television_list(value: Value) -> Option<api::List> {
    let mut object = value.as_object()?.clone();
    let items = match object.remove("items") {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    };
    let list: api::List = serde_json::from_value(Value::Object(object)).ok()?;
    let items = items.into_iter().filter_map(television_item).collect();
    Some(api::List { items, ..list })
}

/// The same title, in the shape the television service answers with.
///
/// Two edits, and both are load-bearing:
///
/// * **The id becomes the numeric one from `path`.** Everything downstream — the detail page, the
///   stream list, the profile's watch marks keyed by item id — is the television service's, and it
///   has never heard of a UUID.
/// * **`null` fields are dropped before parsing.** The web service states an absent number as
///   `"episodeCount": null` where the television one omits the key, and serde's `default` covers the
///   omission rather than the null. Dropping them afterwards would be too late: the parse that fails
///   is the first one.
fn television_item(value: Value) -> Option<api::Item> {
    let mut value = without_nulls(value);
    if let Value::Object(object) = &mut value
        && let Some(id) = object.get("path").and_then(Value::as_str).and_then(numeric_id)
    {
        object.insert("id".to_string(), Value::String(id));
    }
    serde_json::from_value(value).ok()
}

/// Every `null` removed, at every depth. The web service uses null where the television one omits a
/// key, and serde's `default` is about the key being absent.
fn without_nulls(value: Value) -> Value {
    match value {
        Value::Object(object) => Value::Object(
            object
                .into_iter()
                .filter(|(_, value)| !value.is_null())
                .map(|(key, value)| (key, without_nulls(value)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(without_nulls).collect()),
        other => other,
    }
}

/// The numeric DR id at the end of a web `path` (`…/det-blir-i-barbershoppen_631638` → `631638`).
///
/// DR's own catalogue id is in the slug on both services; the web service uses it as its human-
/// readable URL and the television service as its item id.
pub fn numeric_id(path: &str) -> Option<String> {
    let tail = path.rsplit(['/', '_']).next()?;
    let digits = tail.trim_end_matches(|c: char| !c.is_ascii_digit());
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(digits.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_ends_in_the_numeric_id_the_television_service_speaks() {
        assert_eq!(numeric_id("/program/8-stadier-til-et-drab_633648").as_deref(), Some("633648"));
        assert_eq!(
            numeric_id("/saeson/det-blir-i-barbershoppen_631638").as_deref(),
            Some("631638")
        );
        assert_eq!(numeric_id("/kanal/drtv_192099").as_deref(), Some("192099"));
        // A path with no id is not a crash and not a wrong id.
        assert_eq!(numeric_id("/program/something"), None);
        assert_eq!(numeric_id(""), None);
    }

    #[test]
    fn the_entries_array_is_read_out_of_a_page_and_not_out_of_a_string() {
        let html = r#"<script>env.X=1</script>
            {"a":1,"entries":[{"type":"ListEntry","title":"A","list":{"id":"x","size":3,"items":[]}},
                              {"type":"ListEntry","title":"]inside","list":{"id":"y","size":1,"items":[]}}]}
            {"other":{"entries":[{"type":"CustomEntry","title":""}]}}"#;
        let found = entries(html).expect("the page has an entries array");
        assert_eq!(found.len(), 2, "the longer array wins, and the inner bracket does not end it");
        assert_eq!(found[1].title, "]inside");
        assert!(entries("<html>nothing here</html>").is_none());
    }

    #[test]
    fn a_web_item_is_matched_back_to_its_television_id_and_survives_nulls() {
        // Exactly the two differences that matter: a UUID id, and `null` where television omits.
        let raw = r#"{"id":"3aeed7cb-c704-4826-b71b-b3679fa989c8","type":"season",
                      "title":"Stor Mand - Sandheder fra barbershoppen","seasonNumber":1,
                      "episodeCount":null,"availableEpisodeCount":null,"releaseYear":null,
                      "path":"/saeson/det-blir-i-barbershoppen_631638",
                      "images":{"tile":"t","poster":"p","wallpaper":"w"}}"#;
        let value: Value = serde_json::from_str(raw).expect("fixture parses");
        let item = television_item(value).expect("a web item parses as a television item");
        assert_eq!(item.id, "631638");
        assert_eq!(item.kind, "season");
        assert_eq!(item.season_number, 1);
        assert_eq!(item.images.poster, "p");
        assert_eq!(item.release_year, None);
    }
}
