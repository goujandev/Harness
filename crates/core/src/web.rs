//! Web search and page fetching. Private and local addresses are blocked, including via DNS and redirects.
use futures_util::StreamExt;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_broadcast() || a.is_documentation() || a.is_multicast() || o[0] == 0 || o[0] >= 240
                || (o[0] == 100 && (64..128).contains(&o[1])) || (o[0] == 192 && o[1] == 0 && o[2] == 0) || (o[0] == 198 && (18..20).contains(&o[1])))
        }
        IpAddr::V6(a) => {
            let s = a.segments();
            let inner = |hi: u16, lo: u16| is_public(IpAddr::V4(Ipv4Addr::from(((hi as u32) << 16) | lo as u32)));
            if let Some(v4) = a.to_ipv4_mapped() { return is_public(IpAddr::V4(v4)); }
            if s[0] == 0x64 && s[1] == 0xff9b { return inner(s[6], s[7]); }
            if s[0] == 0x2002 { return inner(s[1], s[2]); }
            // Only global unicast, minus documentation and Teredo.
            (s[0] & 0xe000) == 0x2000 && !(s[0] == 0x2001 && (s[1] == 0xdb8 || s[1] == 0))
        }
    }
}

struct PublicOnly;
impl Resolve for PublicOnly {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let all: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            if all.is_empty() || !all.iter().all(|a| is_public(a.ip())) { return Err("blocked: local or private address".into()); }
            Ok(Box::new(all.into_iter()) as Addrs)
        })
    }
}

pub fn check(url: &str) -> Result<reqwest::Url, String> {
    let u = reqwest::Url::parse(url).map_err(|_| format!("Not a valid address: {url}"))?;
    if !matches!(u.scheme(), "http" | "https") { return Err("Only http and https addresses are allowed.".into()); }
    if !u.username().is_empty() || u.password().is_some() { return Err("Addresses with a username or password are not allowed.".into()); }
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']).trim_end_matches('.').to_ascii_lowercase();
    let local = host.is_empty() || host == "localhost" || [".localhost", ".local", ".internal", ".lan", ".home.arpa"].iter().any(|s| host.ends_with(s))
        || host.parse::<IpAddr>().is_ok_and(|ip| !is_public(ip));
    if local { return Err("Blocked: that is a local or private network address.".into()); }
    Ok(u)
}

/// Lower-case host, used for per-site permission.
pub fn site(u: &reqwest::Url) -> String { u.host_str().unwrap_or("").trim_end_matches('.').to_ascii_lowercase() }

pub async fn fetch(url: &str) -> Result<String, String> {
    let mut u = check(url)?;
    let first = site(&u);
    // No proxy: a proxy would resolve names itself and skip the address check.
    let http = reqwest::Client::builder().no_proxy().dns_resolver(Arc::new(PublicOnly)).redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30)).user_agent("Mozilla/5.0 (compatible; page reader)").build().map_err(|e| e.to_string())?;
    for _ in 0..6 {
        let res = http.get(u.clone()).send().await.map_err(|e| format!("Could not open {u}: {}", root_cause(&e)))?;
        if res.status().is_redirection() && let Some(to) = res.headers().get("location").and_then(|l| l.to_str().ok()) {
            let next = check(u.join(to).map_err(|_| "Bad redirect.")?.as_str())?;
            if site(&next) != first { return Ok(format!("This page redirects to another site: {next}\nCall fetch_page with that address to open it.")); }
            u = next;
            continue;
        }
        if !res.status().is_success() { return Err(format!("{u} returned HTTP {}", res.status().as_u16())); }
        let kind = res.headers().get("content-type").and_then(|c| c.to_str().ok()).unwrap_or("text/html").to_ascii_lowercase();
        if !(kind.starts_with("text/") || kind.contains("json") || kind.contains("xml")) { return Err(format!("{u} is not a text page ({kind}).")); }
        let (mut body, mut s) = (Vec::new(), res.bytes_stream());
        while let Some(c) = s.next().await {
            body.extend_from_slice(&c.map_err(|e| root_cause(&e))?);
            if body.len() > 4_000_000 { break; }
        }
        let raw = String::from_utf8_lossy(&body);
        let text = if kind.contains("html") { html_text(&raw) } else { raw.into_owned() };
        return Ok(cut(&text, 40_000));
    }
    Err("Too many redirects.".into())
}

fn root_cause(e: &dyn std::error::Error) -> String {
    let mut c = e;
    while let Some(n) = c.source() { c = n; }
    c.to_string()
}

pub fn cut(s: &str, max: usize) -> String {
    if s.len() <= max { return s.into(); }
    let mut n = max;
    while !s.is_char_boundary(n) { n -= 1; }
    format!("{}\n… cut, {} more characters.", &s[..n], s.len() - n)
}

pub fn html_text(html: &str) -> String {
    static RE: std::sync::OnceLock<Vec<(regex::Regex, &str)>> = std::sync::OnceLock::new();
    let rules = RE.get_or_init(|| {
        let mut v = vec![(r"<!--.*?-->".to_string(), "")];
        for t in ["head", "script", "style", "noscript", "svg", "nav", "footer", "template", "iframe", "form"] { v.push((format!(r"<{t}(\s[^>]*)?>.*?</{t}\s*>"), "")); }
        v.extend([(r"[ \t\r\n]+".to_string(), " "), (r"<h[1-6][^>]*>".into(), "\n\n# "), (r"<li[^>]*>".into(), "\n- "), (r"</t[dh]\s*>".into(), " | "),
            (r"<(br|/p|p|/div|div|/h[1-6]|tr|/ul|/ol|/table|/pre|pre|section|article)[^>]*>".into(), "\n"), (r"<[^>]*>".into(), "")]);
        v.into_iter().map(|(p, r)| (regex::Regex::new(&format!("(?is){p}")).unwrap(), r)).collect()
    });
    let mut s = html.to_string();
    for (re, to) in rules { s = re.replace_all(&s, *to).into_owned(); }
    for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#x27;", "'"), ("&mdash;", "—"), ("&ndash;", "–"), ("&hellip;", "…"), ("&rsquo;", "’"), ("&amp;", "&")] { s = s.replace(a, b); }
    let mut out: Vec<&str> = vec![];
    for l in s.lines().map(str::trim) { if !l.is_empty() || out.last().is_some_and(|p| !p.is_empty()) { out.push(l); } }
    out.join("\n").trim().into()
}

pub async fn search(http: &reqwest::Client, provider: &str, key: &str, query: &str, base: Option<&str>) -> Result<String, String> {
    let req = match provider {
        "tavily" => http.post(base.unwrap_or("https://api.tavily.com/search")).bearer_auth(key).json(&json!({"query": query, "max_results": 8})),
        _ => http.get(reqwest::Url::parse_with_params(base.unwrap_or("https://api.search.brave.com/res/v1/web/search"), [("q", query), ("count", "8")]).map_err(|e| e.to_string())?)
            .header("X-Subscription-Token", key).header("Accept", "application/json"),
    };
    let res = req.timeout(Duration::from_secs(20)).send().await.map_err(|e| format!("Search failed: {}", e.without_url()))?;
    if !res.status().is_success() { return Err(format!("Search failed: HTTP {}", res.status().as_u16())); }
    let v: Value = res.json().await.map_err(|_| "Search returned something unreadable.")?;
    let list = v["web"]["results"].as_array().or(v["results"].as_array()).cloned().unwrap_or_default();
    let s = |x: &Value| html_text(x.as_str().unwrap_or(""));
    let rows: Vec<String> = list.iter().take(8).map(|r| format!("{}\n{}\n{}", s(&r["title"]), r["url"].as_str().unwrap_or(""), cut(&s(if r["description"].is_string() { &r["description"] } else { &r["content"] }), 600))).collect();
    Ok(if rows.is_empty() { "(no results)".into() } else { rows.join("\n\n") })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_private_addresses() {
        for u in ["http://localhost/", "http://127.0.0.1", "http://2130706433/", "http://0x7f.1/", "http://10.1.2.3", "http://192.168.1.1", "http://169.254.169.254/latest", "http://100.64.0.1",
            "http://[::1]/", "http://[::ffff:127.0.0.1]/", "http://[fd00::1]/", "http://[fe80::1]/", "http://[64:ff9b::7f00:1]/", "http://router.local", "http://localhost./", "file:///C:/x", "http://a:b@example.com"] {
            assert!(check(u).is_err(), "{u} was allowed");
        }
        assert_eq!(site(&check("https://Docs.RS/x").unwrap()), "docs.rs");
    }
    #[tokio::test]
    async fn names_that_resolve_to_this_pc_are_blocked() {
        // Bypasses the name check on purpose, to exercise the resolver.
        assert!(PublicOnly.resolve("localhost".parse().unwrap()).await.is_err());
    }
    #[test]
    fn html_becomes_clean_text() {
        let t = html_text("<head><title>x</title></head><body><script>bad()</script><h1>Hi</h1><p>A &amp; <b>B</b></p><ul><li>one<li>two</ul></body>");
        assert_eq!(t, "# Hi\n\nA & B\n\n- one\n- two");
    }
}
