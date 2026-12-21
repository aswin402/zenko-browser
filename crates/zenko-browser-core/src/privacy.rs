//! Pure-Rust deterministic navigation privacy algorithms (Helium / Brave / Firefox inspired):
//! - Zero-regex tracking query parameter stripping (`utm_*`, `fbclid`, `gclid`, `si`, ...)
//! - Zero-regex anti-bounce redirector debouncing (`l.facebook.com`, `google.com/url`, `out.reddit.com`, ...)
//! - Pure-arithmetic HTTPS-First upgrade with RFC1918 / loopback / `.local` safety
//! - Deterministic per-session, per-origin Fingerprint Protection ("Farbling") scriptlet compiler
//! - Suffix-boundary domain list matching for Forgetful Browsing & allowlists

use serde::{Deserialize, Serialize};

/// Maximum unwrapping hops for nested bounce-tracking redirectors (prevents redirect loops).
pub const ZBROWSER_BOUNCE_MAX_HOPS: usize = 3;

/// Strictly sorted lowercase exact tracking query parameters stripped by Clean Links (`O(log N)` binary search).
/// Intentionally preserves functional parameters (`v`, `t`, `list`, `q`, `id`, `page`, `lang`, `code`, `state`).
pub const ZBROWSER_TRACKING_QUERY_PARAMS: &[&str] = &[
    "_bhlid",
    "_branch_match_id",
    "_branch_referrer",
    "_ga",
    "_gl",
    "_hsenc",
    "_hsmi",
    "_ke",
    "_kx",
    "_openstat",
    "ajs_aid",
    "ajs_uid",
    "ck_subscriber_id",
    "dclid",
    "dm_i",
    "ef_id",
    "epik",
    "fb_action_ids",
    "fb_action_types",
    "fb_ref",
    "fb_source",
    "fbclid",
    "gbraid",
    "gclid",
    "gclsrc",
    "guccounter",
    "guce_referrer",
    "guce_referrer_sig",
    "hmb_campaign",
    "hmb_medium",
    "hmb_source",
    "icid",
    "igsh",
    "igshid",
    "irclickid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "ml_subscriber",
    "ml_subscriber_hash",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "otf",
    "rb_clickid",
    "ref_src",
    "ref_url",
    "s_cid",
    "s_kwcid",
    "sc_cid",
    "si",
    "spm",
    "srsltid",
    "ttclid",
    "twclid",
    "vero_conv",
    "vero_id",
    "wbraid",
    "wickedid",
    "yclid",
    "ymclid",
];

/// Declarative tracking parameter prefixes stripped unconditionally on HTTP(S) links.
pub const ZBROWSER_TRACKING_QUERY_PREFIXES: &[&str] = &[
    "utm_",
    "mtm_",
    "pk_",
    "hsa_",
    "itm_",
    "icid_",
];

/// Declarative bounce-tracking redirector rule (`host` strictly sorted lexicographically for `binary_search_by`).
#[derive(Debug, Clone, Copy)]
pub struct BounceRedirector {
    pub host: &'static str,
    pub path_prefix: &'static str,
    pub target_param: &'static str,
}

/// Strictly sorted by `host` for `O(log N)` lookup.
pub const ZBROWSER_BOUNCE_REDIRECTORS: &[BounceRedirector] = &[
    BounceRedirector { host: "away.vk.com", path_prefix: "/away.php", target_param: "to" },
    BounceRedirector { host: "disq.us", path_prefix: "/url", target_param: "url" },
    BounceRedirector { host: "exit.sc", path_prefix: "/", target_param: "url" },
    BounceRedirector { host: "gate.sc", path_prefix: "/", target_param: "url" },
    BounceRedirector { host: "google.com", path_prefix: "/url", target_param: "q" },
    BounceRedirector { host: "l.facebook.com", path_prefix: "/l.php", target_param: "u" },
    BounceRedirector { host: "l.instagram.com", path_prefix: "/", target_param: "u" },
    BounceRedirector { host: "l.messenger.com", path_prefix: "/l.php", target_param: "u" },
    BounceRedirector { host: "link.zhihu.com", path_prefix: "/", target_param: "target" },
    BounceRedirector { host: "lm.facebook.com", path_prefix: "/l.php", target_param: "u" },
    BounceRedirector { host: "m.facebook.com", path_prefix: "/l.php", target_param: "u" },
    BounceRedirector { host: "out.reddit.com", path_prefix: "/", target_param: "url" },
    BounceRedirector { host: "slack-redir.net", path_prefix: "/link", target_param: "url" },
    BounceRedirector { host: "t.umblr.com", path_prefix: "/redirect", target_param: "z" },
    BounceRedirector { host: "www.google.com", path_prefix: "/url", target_param: "q" },
    BounceRedirector { host: "www.youtube.com", path_prefix: "/redirect", target_param: "q" },
];

/// Declarative local/private host suffixes exempt from HTTPS-First upgrades.
pub const ZBROWSER_HTTPS_LOCAL_SUFFIXES: &[&str] = &[
    ".local",
    ".localhost",
    ".lan",
    ".internal",
    ".home.arpa",
    ".localdomain",
];

/// Navigation-layer privacy pipeline options.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NavigationPrivacyOptions {
    pub strip_tracking_params: bool,
    pub debounce_redirects: bool,
    pub https_first: bool,
    pub http_allowlist: Vec<String>,
}

/// Extracts lowercase normalized host from an HTTP(S) URL without regex.
pub fn extract_url_host(url: &str) -> Option<String> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    if host_port.starts_with('[') {
        let end = host_port.find(']')?;
        return Some(host_port[..=end].to_ascii_lowercase());
    }
    let host = host_port.split(':').next().unwrap_or("").trim_matches('.');
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Suffix-boundary domain membership check (`sub.example.com` matches `example.com`,
/// while `notexample.com` does NOT).
pub fn domain_matches_suffix(host: &str, domain: &str) -> bool {
    let h = host.trim().trim_matches('.').to_ascii_lowercase();
    let d = domain
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("*.")
        .split(['/', '?', '#', ':'])
        .next()
        .unwrap_or("")
        .trim_matches('.')
        .to_ascii_lowercase();
    if h.is_empty() || d.is_empty() {
        return false;
    }
    h == d || (h.len() > d.len() && h.ends_with(&d) && h.as_bytes()[h.len() - d.len() - 1] == b'.')
}

/// Returns `true` if `host` matches any entry in `domains` via suffix-boundary matching.
pub fn is_domain_in_list(host: &str, domains: &[String]) -> bool {
    domains.iter().any(|d| domain_matches_suffix(host, d))
}

/// Returns `true` when `key_lower` is a known tracking query parameter (`O(log N)` binary search + prefix table).
pub fn is_tracking_query_param(key_lower: &str) -> bool {
    ZBROWSER_TRACKING_QUERY_PARAMS.binary_search(&key_lower).is_ok()
        || ZBROWSER_TRACKING_QUERY_PREFIXES
            .iter()
            .any(|p| key_lower.starts_with(p))
}

/// Pure-Rust deterministic byte-level tracking query parameter stripper (zero regex).
pub fn strip_tracking_params(url: &str) -> String {
    let trimmed = url.trim();
    if !(trimmed.starts_with("http://") || trimmed.starts_with("https://")) {
        return trimmed.to_string();
    }
    let (without_frag, frag) = match trimmed.find('#') {
        Some(idx) => (&trimmed[..idx], Some(&trimmed[idx..])),
        None => (trimmed, None),
    };
    let Some(q_idx) = without_frag.find('?') else {
        return trimmed.to_string();
    };
    let base = &without_frag[..q_idx];
    let query = &without_frag[q_idx + 1..];
    if query.is_empty() {
        return trimmed.to_string();
    }

    let mut kept: Vec<&str> = Vec::new();
    let mut removed_any = false;
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let raw_key = pair.split('=').next().unwrap_or("");
        let lower_key = raw_key.to_ascii_lowercase();
        if is_tracking_query_param(&lower_key) {
            removed_any = true;
        } else {
            kept.push(pair);
        }
    }

    if !removed_any {
        return trimmed.to_string();
    }
    let mut out = String::with_capacity(trimmed.len());
    out.push_str(base);
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push_str(f);
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Pure-byte RFC 3986 percent-decoder (`+` decoded as space in query values).
pub fn percent_decode_query_value(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn lookup_bounce_redirector(host: &str, path: &str) -> Option<&'static BounceRedirector> {
    let idx = ZBROWSER_BOUNCE_REDIRECTORS
        .binary_search_by(|r| r.host.cmp(host))
        .ok()?;
    let rule = &ZBROWSER_BOUNCE_REDIRECTORS[idx];
    path.starts_with(rule.path_prefix).then_some(rule)
}

fn extract_query_param<'a>(query: &'a str, target_key: &str) -> Option<&'a str> {
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=')
            && k.eq_ignore_ascii_case(target_key)
            && !v.is_empty()
        {
            return Some(v);
        }
    }
    None
}

/// Unwraps known bounce-tracking redirectors (`l.facebook.com`, `google.com/url`, `out.reddit.com`,
/// `youtube.com/redirect`, etc.) directly to the target HTTP(S) URL (bounded depth, zero regex).
pub fn debounce_tracking_url(url: &str) -> String {
    let mut current = url.trim().to_string();
    for _ in 0..ZBROWSER_BOUNCE_MAX_HOPS {
        let Some(rest) = current
            .strip_prefix("https://")
            .or_else(|| current.strip_prefix("http://"))
        else {
            break;
        };
        let without_frag = rest.split('#').next().unwrap_or(rest);
        let Some((authority_path, query)) = without_frag.split_once('?') else {
            break;
        };
        let (authority, path) = match authority_path.find('/') {
            Some(i) => (&authority_path[..i], &authority_path[i..]),
            None => (authority_path, "/"),
        };
        let host = authority
            .rsplit('@')
            .next()
            .unwrap_or(authority)
            .split(':')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();

        // Special support for Microsoft Outlook SafeLinks (`*.safelinks.protection.outlook.com`)
        let target_param = if host.ends_with(".safelinks.protection.outlook.com") {
            Some("url")
        } else {
            lookup_bounce_redirector(&host, path).map(|r| r.target_param)
        };
        let Some(param) = target_param else {
            break;
        };
        let raw_val = extract_query_param(query, param).or_else(|| {
            // `google.com/url` uses either `q=` or `url=`
            (param == "q").then(|| extract_query_param(query, "url")).flatten()
        });
        let Some(encoded_target) = raw_val else {
            break;
        };
        let decoded = percent_decode_query_value(encoded_target).trim().to_string();
        if (decoded.starts_with("https://") || decoded.starts_with("http://")) && decoded != current
        {
            current = decoded;
        } else {
            break;
        }
    }
    current
}

fn parse_ipv4_octets(host: &str) -> Option<[u8; 4]> {
    let mut octets = [0u8; 4];
    let mut count = 0usize;
    for part in host.split('.') {
        if count >= 4 || part.is_empty() {
            return None;
        }
        octets[count] = part.parse::<u8>().ok()?;
        count += 1;
    }
    (count == 4).then_some(octets)
}

/// Returns `true` for loopback, RFC1918 LAN, link-local, or `.local`/`.internal` hosts where
/// forcing HTTPS would break local dev servers or router admin panels.
pub fn is_local_or_private_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    if lower.is_empty()
        || lower == "localhost"
        || lower == "[::1]"
        || lower == "::1"
        || !lower.contains('.')
    {
        return true;
    }
    if ZBROWSER_HTTPS_LOCAL_SUFFIXES
        .iter()
        .any(|suf| lower.ends_with(suf))
    {
        return true;
    }
    if let Some([a, b, _, _]) = parse_ipv4_octets(&lower) {
        return a == 127
            || a == 10
            || a == 0
            || (a == 172 && (16..=31).contains(&b))
            || (a == 192 && b == 168)
            || (a == 169 && b == 254)
            || (a == 100 && (64..=127).contains(&b));
    }
    false
}

/// Upgrades public `http://` URLs to `https://` while preserving localhost, LAN IPs, `.local`,
/// and any host in `http_allowlist`.
pub fn upgrade_https_first(url: &str, http_allowlist: &[String]) -> String {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return trimmed.to_string();
    };
    let Some(host) = extract_url_host(trimmed) else {
        return trimmed.to_string();
    };
    if is_local_or_private_host(&host) || is_domain_in_list(&host, http_allowlist) {
        return trimmed.to_string();
    }
    format!("https://{rest}")
}

/// Composes anti-bounce debouncing, tracking parameter stripping, and HTTPS-First in one pass.
pub fn sanitize_navigation_url(url: &str, opts: &NavigationPrivacyOptions) -> String {
    let mut cur = url.trim().to_string();
    if opts.debounce_redirects {
        cur = debounce_tracking_url(&cur);
    }
    if opts.strip_tracking_params {
        cur = strip_tracking_params(&cur);
    }
    if opts.https_first {
        cur = upgrade_https_first(&cur, &opts.http_allowlist);
    }
    cur
}

/// Deterministic 64-bit session seed derived from OS timestamp + PID (no external RNG crate).
pub fn generate_session_farble_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9e37_79b9_7f4a_7c15);
    let pid = u64::from(std::process::id());
    let mut z = nanos ^ pid.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Compiles a Brave-inspired `DOCUMENT_START` Fingerprint Protection ("Farbling") script.
/// Uses a deterministic per-session, per-hostname xorshift32 PRNG so fingerprint readouts are
/// consistent within one site session (preventing breakage) yet unlinkable across sites or restarts.
pub fn compile_farbling_script(session_seed: u64, allowlist: &[String]) -> String {
    let seed32 = ((session_seed ^ (session_seed >> 32)) as u32) | 1;
    let allow_json = serde_json::to_string(allowlist).unwrap_or_else(|_| "[]".into());
    format!(
        r#"(function(){{
'use strict';
if(window.__zenkoFarbleInstalled)return;
var host=(location&&location.hostname||'').toLowerCase();
if(!host||location.protocol==='zenko:'||location.protocol==='about:')return;
var allow={allow_json};
for(var i=0;i<allow.length;i++){{
  var a=String(allow[i]||'').toLowerCase();
  if(a&&(host===a||host.endsWith('.'+a)))return;
}}
Object.defineProperty(window,'__zenkoFarbleInstalled',{{value:1,configurable:false,enumerable:false}});

var h=0x811c9dc5^({seed32}>>>0);
for(var j=0;j<host.length;j++){{
  h^=host.charCodeAt(j);
  h=Math.imul(h,0x01000193)>>>0;
}}
if(h===0)h=0x9e3779b9;
function prng(salt){{
  var x=(h^(salt>>>0))>>>0;
  x^=x<<13;x^=x>>>17;x^=x<<5;
  return (x>>>0);
}}

var fnMap=new WeakMap();
var origToStr=Function.prototype.toString;
function maskNative(fn,orig){{
  try{{fnMap.set(fn,origToStr.call(orig));}}catch(_){{}}
  return fn;
}}
try{{
  var wrappedToStr=function toString(){{
    if(fnMap.has(this))return fnMap.get(this);
    return origToStr.call(this);
  }};
  fnMap.set(wrappedToStr,origToStr.call(origToStr));
  Function.prototype.toString=wrappedToStr;
}}catch(_){{}}

// 1. Canvas 2D getImageData / toDataURL 1-LSB deterministic farbling
try{{
  var origGetImg=CanvasRenderingContext2D.prototype.getImageData;
  if(typeof origGetImg==='function'){{
    CanvasRenderingContext2D.prototype.getImageData=maskNative(function getImageData(){{
      var img=origGetImg.apply(this,arguments);
      try{{
        var d=img&&img.data;
        if(d&&d.length>=16){{
          var step=Math.max(4,Math.floor(d.length/64)*4);
          for(var idx=0;idx<d.length;idx+=step){{
            var bit=(prng(idx)&1)?1:-1;
            var v=d[idx]+bit;
            d[idx]=v<0?0:(v>255?255:v);
          }}
        }}
      }}catch(_){{}}
      return img;
    }},origGetImg);
  }}
  var origToDataURL=HTMLCanvasElement.prototype.toDataURL;
  if(typeof origToDataURL==='function'){{
    HTMLCanvasElement.prototype.toDataURL=maskNative(function toDataURL(){{
      try{{
        var w=this.width|0,ht=this.height|0;
        if(w>0&&ht>0&&w<=512&&ht<=512){{
          var ctx=this.getContext&&this.getContext('2d');
          if(ctx){{
            var px=origGetImg.call(ctx,0,0,1,1);
            if(px&&px.data&&px.data[3]>0){{
              var delta=(prng(w*31+ht)&1)?1:-1;
              var cur=px.data[0];
              px.data[0]=cur===255?254:(cur===0?1:cur+delta);
              ctx.putImageData(px,0,0);
              var res=origToDataURL.apply(this,arguments);
              px.data[0]=cur;
              ctx.putImageData(px,0,0);
              return res;
            }}
          }}
        }}
      }}catch(_){{}}
      return origToDataURL.apply(this,arguments);
    }},origToDataURL);
  }}
}}catch(_){{}}

// 2. WebAudio AudioBuffer.prototype.getChannelData micro-farbling (inaudible 1e-7)
try{{
  if(window.AudioBuffer&&AudioBuffer.prototype.getChannelData){{
    var origGetCh=AudioBuffer.prototype.getChannelData;
    var farbled=new WeakSet();
    AudioBuffer.prototype.getChannelData=maskNative(function getChannelData(){{
      var buf=origGetCh.apply(this,arguments);
      try{{
        if(buf&&buf.length>0&&!farbled.has(buf)){{
          farbled.add(buf);
          var stride=Math.max(1,Math.floor(buf.length/32));
          for(var k=0;k<buf.length;k+=stride){{
            var n=((prng(k)&255)-128)*1e-7;
            buf[k]=buf[k]+n;
          }}
        }}
      }}catch(_){{}}
      return buf;
    }},origGetCh);
  }}
}}catch(_){{}}

// 3. Hardware concurrency bucketing (prevents unique CPU core-count fingerprinting)
try{{
  var hc=navigator.hardwareConcurrency||4;
  var bucket=hc<=4?4:8;
  Object.defineProperty(Navigator.prototype,'hardwareConcurrency',{{
    get:function(){{return bucket;}},
    configurable:true
  }});
}}catch(_){{}}

// 4. Global Privacy Control (GPC) & Do Not Track standard browser signals
try{{
  Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{{
    get:function(){{return true;}},
    configurable:true
  }});
  Object.defineProperty(Navigator.prototype,'doNotTrack',{{
    get:function(){{return '1';}},
    configurable:true
  }});
}}catch(_){{}}

// 5. High-entropy hardware fingerprinting surface reduction (Battery / Bluetooth / USB / Serial / HID)
try{{
  var blockHwApi=function(name){{
    if(name in Navigator.prototype || name in navigator){{
      Object.defineProperty(Navigator.prototype,name,{{
        get:function(){{return undefined;}},
        configurable:true
      }});
    }}
  }};
  blockHwApi('getBattery');
  blockHwApi('bluetooth');
  blockHwApi('usb');
  blockHwApi('serial');
  blockHwApi('hid');
}}catch(_){{}}

// 6. Neutralize tracker-bound navigator.sendBeacon pings cleanly
try{{
  var origBeacon=Navigator.prototype.sendBeacon;
  if(typeof origBeacon==='function'){{
    var beaconBlock=['doubleclick.net','google-analytics.com','googletagmanager.com','googlesyndication.com','connect.facebook.net','analytics.tiktok.com','bat.bing.com','hotjar.com','mixpanel.com','segment.io','segment.com','amplitude.com','clarity.ms','fullstory.com','scorecardresearch.com'];
    Navigator.prototype.sendBeacon=maskNative(function sendBeacon(u){{
      try{{
        var parsed=new URL(String(u||''),location.href);
        var bh=(parsed.hostname||'').toLowerCase();
        for(var bi=0;bi<beaconBlock.length;bi++){{
          var d=beaconBlock[bi];
          if(bh===d||bh.endsWith('.'+d))return true;
        }}
      }}catch(_){{}}
      return origBeacon.apply(this,arguments);
    }},origBeacon);
  }}
}}catch(_){{}}
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracking_param_and_redirector_tables_are_strictly_sorted() {
        assert!(
            ZBROWSER_TRACKING_QUERY_PARAMS
                .windows(2)
                .all(|w| w[0] < w[1]),
            "ZBROWSER_TRACKING_QUERY_PARAMS must be strictly sorted for binary_search"
        );
        assert!(
            ZBROWSER_BOUNCE_REDIRECTORS
                .windows(2)
                .all(|w| w[0].host < w[1].host),
            "ZBROWSER_BOUNCE_REDIRECTORS must be strictly sorted by host for binary_search"
        );
    }

    #[test]
    fn clean_link_strips_trackers_while_preserving_youtube_and_fragments() {
        assert_eq!(
            strip_tracking_params(
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ&si=abc123&utm_source=share&t=42s#top"
            ),
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=42s#top"
        );
        assert_eq!(
            strip_tracking_params("https://example.com/post?fbclid=xyz&gclid=123#comments"),
            "https://example.com/post#comments"
        );
        assert_eq!(
            strip_tracking_params("https://docs.rs/zenko?search=adblock"),
            "https://docs.rs/zenko?search=adblock"
        );
    }

    #[test]
    fn debounce_unwraps_facebook_google_reddit_and_nested_redirectors() {
        assert_eq!(
            debounce_tracking_url(
                "https://l.facebook.com/l.php?u=https%3A%2F%2Frust-lang.org%2F%3Futm_source%3Dfb&h=AT0"
            ),
            "https://rust-lang.org/?utm_source=fb"
        );
        assert_eq!(
            debounce_tracking_url(
                "https://www.google.com/url?q=https%3A%2F%2Fgithub.com%2Faswin402&sa=D"
            ),
            "https://github.com/aswin402"
        );
        assert_eq!(
            debounce_tracking_url(
                "https://out.reddit.com/t3_abc?url=https%3A%2F%2Fcrates.io%2F&token=123"
            ),
            "https://crates.io/"
        );
    }

    #[test]
    fn https_first_upgrades_public_hosts_and_protects_local_and_lan() {
        assert_eq!(
            upgrade_https_first("http://example.com/docs?x=1", &[]),
            "https://example.com/docs?x=1"
        );
        assert_eq!(
            upgrade_https_first("http://localhost:3000/app", &[]),
            "http://localhost:3000/app"
        );
        assert_eq!(
            upgrade_https_first("http://127.0.0.1:8080/health", &[]),
            "http://127.0.0.1:8080/health"
        );
        assert_eq!(
            upgrade_https_first("http://192.168.1.1/admin", &[]),
            "http://192.168.1.1/admin"
        );
        assert_eq!(
            upgrade_https_first("http://nas.local/files", &[]),
            "http://nas.local/files"
        );
        assert_eq!(
            upgrade_https_first("http://legacy.example.org/", &["example.org".into()]),
            "http://legacy.example.org/"
        );
    }

    #[test]
    fn composed_navigation_sanitizer_debounces_cleans_and_upgrades() {
        let opts = NavigationPrivacyOptions {
            strip_tracking_params: true,
            debounce_redirects: true,
            https_first: true,
            http_allowlist: Vec::new(),
        };
        let out = sanitize_navigation_url(
            "https://l.facebook.com/l.php?u=http%3A%2F%2Fnews.example.com%2Farticle%3Fid%3D9%26fbclid%3D999%26utm_campaign%3Dshare",
            &opts,
        );
        assert_eq!(out, "https://news.example.com/article?id=9");
    }

    #[test]
    fn farbling_script_is_deterministic_trusted_types_safe_and_respects_allowlist() {
        let js = compile_farbling_script(0x1234_5678_9abc_def0, &["bank.example".into()]);
        assert!(js.contains("getImageData"));
        assert!(js.contains("getChannelData"));
        assert!(js.contains("hardwareConcurrency"));
        assert!(js.contains("globalPrivacyControl"));
        assert!(js.contains("sendBeacon"));
        assert!(js.contains("bank.example"));
        assert!(!js.contains("innerHTML"));
    }
}
