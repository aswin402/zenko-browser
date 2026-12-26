//! Pure-Rust native ad, tracker, cosmetic, and scriptlet blocking engine (**Zenko Shield**).
//!
//! Inspired by **Brave `adblock-rust`**, **uBlock Origin (`uAssets`)**, and **AdGuard**:
//! - Zero external regex crates, zero C/C++ dependencies, zero `.unwrap()` in production code.
//! - Parses Adblock Plus (ABP), uBlock Origin (`##+js(...)`), and `/etc/hosts` filter syntax
//!   deterministically in Rust.
//! - Compiles into **WebKit Content Blocker DFA JSON** (strictly obeying WebKit's regex &
//!   `if-domain`/`unless-domain`/`ignore-previous-rules` ordering rules) for native C++
//!   blocking at WebKit's network boundary.
//! - Generates a TrustedHTML-safe `DOCUMENT_START` Shield user script implementing uBO-grade
//!   `json-prune`, `set-constant`, `abort-on-property-read`, YouTube player/feed/Shorts JSON
//!   ad pruning (`adPlacements`, `playerAds`, `adSlots`, `enforcementMessageViewModel`), and
//!   event-driven SSAI (Server-Side Ad Insertion) instant skip + mute recovery.

use crate::constants::{
    ZBROWSER_ADBLOCK_CUSTOM_RULES_FILENAME, ZBROWSER_ADBLOCK_LISTS_DIR,
    ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES, ZBROWSER_SHIELD_MSG_HANDLER, ZBROWSER_TRACKER_DOMAINS,
};
use crate::error::Result;
use crate::vault::write_owner_only_atomic;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Protection aggressiveness level for Zenko Shield.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AdblockLevel {
    #[default]
    Standard,
    Aggressive,
}

impl AdblockLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Aggressive => "aggressive",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "aggressive" | "strict" | "max" => Self::Aggressive,
            _ => Self::Standard,
        }
    }
}

/// Declarative community open-source filter list source (MIT / GPL / Public Domain).
#[derive(Debug, Clone, Copy, Serialize)]
pub struct FilterListSource {
    pub id: &'static str,
    pub label: &'static str,
    pub filename: &'static str,
    pub url: &'static str,
    pub max_bytes: usize,
    pub note: &'static str,
}

/// Curated upstream open-source adblock filter lists downloaded on demand into
/// `~/.zenko/adblock_lists/` when the user clicks "Update filter lists".
pub const ZBROWSER_ADBLOCK_LIST_SOURCES: &[FilterListSource] = &[
    FilterListSource {
        id: "ubo_quick_fixes",
        label: "uBlock Origin Quick Fixes",
        filename: "ubo_quick_fixes.txt",
        url: "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/quick-fixes.txt",
        max_bytes: 512 * 1024,
        note: "Rapid YouTube & streaming anti-adblock/scriptlet fixes from uBlockOrigin/uAssets",
    },
    FilterListSource {
        id: "peter_lowe",
        label: "Peter Lowe Ad & Tracker List",
        filename: "peter_lowe.txt",
        url: "https://pgl.yoyo.org/adservers/serverlist.php?hostformat=adblockplus&showintro=0&mimetype=plaintext",
        max_bytes: 512 * 1024,
        note: "High-precision ad & tracking server host list with near-zero false positives",
    },
    FilterListSource {
        id: "ubo_badware_privacy",
        label: "uBlock Origin Privacy",
        filename: "ubo_privacy.txt",
        url: "https://raw.githubusercontent.com/uBlockOrigin/uAssets/master/filters/privacy.txt",
        max_bytes: 1024 * 1024,
        note: "Telemetry, beacon, and cross-site tracker blocking rules from uAssets",
    },
];

/// Expanded built-in ad, programmatic, video-ad, popunder, and tracker domains (sorted).
/// Combined with `ZBROWSER_TRACKER_DOMAINS` for immediate zero-network protection on launch.
pub const ZBROWSER_ADBLOCK_EXTRA_AD_DOMAINS: &[&str] = &[
    "2o7.net",
    "33across.com",
    "3lift.com",
    "a-mo.net",
    "ad-delivery.net",
    "adblade.com",
    "adbrn.com",
    "adcolony.com",
    "addthis.com",
    "adform.net",
    "adfox.ru",
    "adgrx.com",
    "adhigh.net",
    "adition.com",
    "adjug.com",
    "adkernel.com",
    "adlightning.com",
    "admanmedia.com",
    "admantx.com",
    "admarvel.com",
    "admixer.net",
    "admob.com",
    "adnium.com",
    "adnuntius.com",
    "adocean.pl",
    "adoric.com",
    "adotmob.com",
    "adpushup.com",
    "adrecover.com",
    "adriver.ru",
    "adroll.com",
    "ads-api.twitter.com",
    "ads.google.com",
    "ads.pinterest.com",
    "ads.pubmatic.com",
    "ads.snapchat.com",
    "ads.youtube.com",
    "adsafeprotected.com",
    "adsdk.yandex.ru",
    "adsninja.ca",
    "adsymptotic.com",
    "adtarget.me",
    "adtech.de",
    "adtechus.com",
    "adthrive.com",
    "adtrue.com",
    "advertising.com",
    "adzerk.net",
    "agkn.com",
    "alexametrics.com",
    "amazon-adsystem.com",
    "aniview.com",
    "appier.net",
    "applovin.com",
    "appnexus.com",
    "aps.amazon.com",
    "atdmt.com",
    "audienceproject.com",
    "avocet.io",
    "bannerflow.com",
    "bannersnack.com",
    "betrad.com",
    "bidr.io",
    "bidswitch.net",
    "bidtellect.com",
    "bizible.com",
    "blueconic.net",
    "bluekai.com",
    "bnmla.com",
    "brightroll.com",
    "bttrack.com",
    "buysellads.com",
    "carbonads.net",
    "cedexis.com",
    "celtra.com",
    "clickadu.com",
    "clickcease.com",
    "clicktale.net",
    "cloudflareinsights.com",
    "coinhive.com",
    "conative.de",
    "connexity.net",
    "contextweb.com",
    "conversantmedia.com",
    "crwdcntrl.net",
    "ctnsnet.com",
    "dable.io",
    "deepintent.com",
    "districtm.io",
    "dotomi.com",
    "doubleverify.com",
    "dpclk.com",
    "dsp.io",
    "dtscout.com",
    "dynatrace.com",
    "emxdgt.com",
    "ero-advertising.com",
    "evergage.com",
    "exoclick.com",
    "eyeota.net",
    "ezoic.net",
    "fastclick.net",
    "flashtalking.com",
    "fpnpmcdn.net",
    "freestar.com",
    "fwmrm.net",
    "gemius.pl",
    "getclicky.com",
    "go-mpulse.net",
    "gumgum.com",
    "histats.com",
    "hubspot.com",
    "ib-ibi.com",
    "id5-sync.com",
    "imrworldwide.com",
    "infolinks.com",
    "innovid.com",
    "inmobi.com",
    "insurads.com",
    "integralads.com",
    "intellitxt.com",
    "intentiq.com",
    "ipredictive.com",
    "ironsrc.com",
    "jwpcdn.com",
    "kargo.com",
    "kissmetrics.com",
    "kissmetrics.io",
    "kochava.com",
    "leadpages.net",
    "lijit.com",
    "lkqd.net",
    "loopme.me",
    "lotame.com",
    "marketo.net",
    "media6degrees.com",
    "mediaplex.com",
    "mediavine.com",
    "mgid.com",
    "moengage.com",
    "mookie1.com",
    "mxpnl.com",
    "narrative.io",
    "nativeads.com",
    "nativo.com",
    "navegg.com",
    "netmng.com",
    "nextmillmedia.com",
    "nielsen.com",
    "nitropay.com",
    "npttech.com",
    "onetag-sys.com",
    "online-metrix.net",
    "openadstream.com",
    "optimizely.com",
    "outbrainimg.com",
    "ownpage.fr",
    "parsely.com",
    "permutive.com",
    "pixel.advertising.com",
    "plista.com",
    "popads.net",
    "popcash.net",
    "postrelease.com",
    "prebid.org",
    "propellerads.com",
    "proper.io",
    "quantcount.com",
    "raptive.com",
    "revcontent.com",
    "rfihub.com",
    "richaudience.com",
    "rkdms.com",
    "rlcdn.com",
    "rtmark.net",
    "s-onetag.com",
    "sail-horizon.com",
    "scarabresearch.com",
    "serving-sys.com",
    "simpli.fi",
    "sitescout.com",
    "skimresources.com",
    "smartclip.net",
    "smilewanted.com",
    "snigelweb.com",
    "sonobi.com",
    "sovrn.com",
    "spotxchange.com",
    "springserve.com",
    "stackadapt.com",
    "statcounter.com",
    "stickyadstv.com",
    "storygize.net",
    "streamrail.com",
    "summerhamster.com",
    "superawesome.tv",
    "tapjoy.com",
    "thetradedesk.com",
    "theadx.com",
    "tidaltv.com",
    "tinypass.com",
    "trafficfactory.biz",
    "trafficjunky.net",
    "tremorhub.com",
    "tribalfusion.com",
    "tru.am",
    "trvdp.com",
    "turn.com",
    "tynt.com",
    "undertone.com",
    "unrulymedia.com",
    "vdo.ai",
    "vertamedia.com",
    "vidazoo.com",
    "videohub.tv",
    "vungle.com",
    "weborama.fr",
    "webtrends.com",
    "widespace.com",
    "wzrkt.com",
    "xad.com",
    "xplosion.de",
    "yahoo.com/p.gif",
    "yandex.ru/metrika",
    "ybp.yahoo.com",
    "yieldlab.net",
    "yieldlove.com",
    "yieldoptimizer.com",
    "zeotap.com",
    "zergnet.com",
];

/// Aggressive-mode extra social widgets, push/annoyance brokers, and behavioral beacons.
pub const ZBROWSER_ADBLOCK_AGGRESSIVE_DOMAINS: &[&str] = &[
    "alb.reddit.com",
    "analytics.google.com",
    "analytics.twitter.com",
    "bat.bing.com",
    "browser-intake-datadoghq.com",
    "cdn.onesignal.com",
    "collector.github.com",
    "events.redditmedia.com",
    "facebook.com/tr",
    "graph.facebook.com",
    "imasdk.googleapis.com",
    "log-ingestion.tiktokv.com",
    "mcs.tiktok.com",
    "onesignal.com",
    "pixel.facebook.com",
    "pixel.reddit.com",
    "pixel.wp.com",
    "s.pinimg.com/ct",
    "sc-static.net",
    "stats.g.doubleclick.net",
    "stats.wp.com",
    "tr.snapchat.com",
    "track.hubspot.com",
    "vortex.data.microsoft.com",
];

/// Built-in surgical YouTube + global ABP/uBO filter pack compiled into WebKit C++ DFA +
/// `DOCUMENT_START` scriptlets. Carefully avoids blocking core playback hosts (`googlevideo.com`,
/// `ytimg.com`, `ggpht.com`, `googleapis.com`, `/youtubei/v1/player`) so YouTube streams never
/// stall or show "Something went wrong".
pub const ZBROWSER_ADBLOCK_BUILTIN_ABP_RULES: &str = r#"
! Zenko Shield — Built-in Native YouTube & Web Ad/Tracker Rules (uAssets + Brave Shields inspired)
||youtube.com/pagead/
||youtube.com/api/stats/ads
||youtube.com/ptracking
||youtube.com/get_midroll_info
||youtube.com/ad_data_204
||youtube.com/youtubei/v1/player/ad_break
||googleads.g.doubleclick.net^
||static.doubleclick.net^
||ad.doubleclick.net^
||pubads.g.doubleclick.net^
||securepubads.g.doubleclick.net^
||pagead2.googlesyndication.com/pagead/
||tpc.googlesyndication.com^
||adservice.google.com/adsid/
||adservice.google.com/pagead/
||ade.googlesyndication.com^
||partner.googleadservices.com^

! YouTube native C++ cosmetic hiding (including :has() empty-card collapse)
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-ad-slot-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-in-feed-ad-layout-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-display-ad-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-promoted-sparkles-web-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-promoted-sparkles-text-search-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-promoted-video-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-banner-promo-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-statement-banner-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-brand-video-singleton-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-brand-video-shelf-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-action-companion-ad-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-companion-slot-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-player-legacy-desktop-watch-ads-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"]
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-merch-shelf-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytm-promoted-sparkles-web-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com###masthead-ad
youtube.com,youtu.be,m.youtube.com,music.youtube.com###player-ads
youtube.com,youtu.be,m.youtube.com,music.youtube.com##.ytp-ad-overlay-container
youtube.com,youtu.be,m.youtube.com,music.youtube.com##.ytp-ad-text-overlay
youtube.com,youtu.be,m.youtube.com,music.youtube.com##.ytp-ad-image-overlay
youtube.com,youtu.be,m.youtube.com,music.youtube.com##.ytp-ad-player-overlay-flyout-cta
youtube.com,youtu.be,m.youtube.com,music.youtube.com##.ytd-mealbar-promo-renderer
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-enforcement-message-view-model
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-rich-item-renderer:has(ytd-ad-slot-renderer)
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-rich-section-renderer:has(ytd-statement-banner-renderer)
youtube.com,youtu.be,m.youtube.com,music.youtube.com##ytd-reel-video-renderer:has(ytd-ad-slot-renderer)

! Global low-false-positive cosmetic ad containers
##ins.adsbygoogle
##.adsbygoogle
##[id^="google_ads_iframe"]
##[id^="div-gpt-ad"]
##[data-ad-slot]
##[data-ad-unit]
##amp-ad
##amp-embed[type="taboola"]
###taboola-below-article-thumbnails
##.OUTBRAIN
##iframe[src*="doubleclick.net"]
##iframe[src*="googlesyndication.com"]

! uBlock Origin compatible YouTube scriptlets
youtube.com,youtu.be,m.youtube.com,music.youtube.com##+js(json-prune, adPlacements playerAds adSlots adBreakHeartbeatParams adBreakParams adThrottlingParameters playerResponse.adPlacements playerResponse.playerAds playerResponse.adSlots playerResponse.adBreakHeartbeatParams auxiliaryUi.messageRenderers.enforcementMessageViewModel)
youtube.com,youtu.be,m.youtube.com,music.youtube.com##+js(set-constant, ytInitialPlayerResponse.adPlacements, undefined)
youtube.com,youtu.be,m.youtube.com,music.youtube.com##+js(set-constant, ytInitialPlayerResponse.playerAds, undefined)
youtube.com,youtu.be,m.youtube.com,music.youtube.com##+js(set-constant, ytInitialPlayerResponse.adSlots, undefined)
"#;

/// Declarative EasyList Cookie / Fanboy Annoyances inspired GDPR & cookie consent banner blocker rules.
/// Hides consent walls & blocks third-party CMP SDKs without breaking login or site dialogs.
pub const ZBROWSER_COOKIE_BANNER_BUILTIN_RULES: &str = r#"
! Zenko Shield — Cookie Consent Banner & CMP Blocker (Brave / EasyList Cookie inspired)
||cdn.cookielaw.org^$third-party
||consent.cookiebot.com^$third-party
||consentcdn.cookiebot.com^$third-party
||sdk.privacy-center.org^$third-party
||cmp.quantcast.com^$third-party
||quantcast.mgr.consensu.org^$third-party
||cdn.privacy-mgmt.com^$third-party
||app.usercentrics.eu^$third-party
||cmp.osano.com^$third-party
||cdn-cookieyes.com^$third-party
||consent.trustarc.com^$third-party
||app.termly.io^$third-party
||cdn.iubenda.com/cs/^$third-party
###onetrust-banner-sdk
###onetrust-consent-sdk
###CybotCookiebotDialog
###CybotCookiebotDialogBodyUnderlay
##.qc-cmp2-container
###didomi-host
###truste-consent-track
##[id^="sp_message_container_"]
##.cky-consent-container
##.cky-overlay
##.osano-cm-window
##.osano-cm-dialog
##.klaro
###cmplz-cookiebanner-container
###usercentrics-root
###iubenda-cs-banner
##.fc-consent-root
###cookie-law-info-bar
###cookieNotice
###cookie-notice
##.cc-window.cc-banner
"#;

/// Supported uBO/AdGuard scriptlet primitives executed safely at `DOCUMENT_START`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptletKind {
    JsonPrune,
    SetConstant,
    AbortOnPropertyRead,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptletRule {
    pub domains: Vec<String>,
    pub kind: ScriptletKind,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkRule {
    pub raw: String,
    pub domain: String,
    pub path_prefix: String,
    pub exception: bool,
    pub third_party_only: bool,
    pub first_party_only: bool,
    pub if_domains: Vec<String>,
    pub unless_domains: Vec<String>,
    pub resource_types: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CosmeticRule {
    pub selector: String,
    pub if_domains: Vec<String>,
    pub unless_domains: Vec<String>,
}

/// Result of querying [`AdblockEngine::check_network_request`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdblockMatch {
    Allowed,
    Blocked { rule: String },
    ExceptionAllowed { rule: String },
}

impl AdblockMatch {
    pub fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked { .. })
    }
}

/// Summary statistics surfaced in `zenko://settings` (Privacy & Vault).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdblockStats {
    pub network_rules: usize,
    pub exception_rules: usize,
    pub cosmetic_rules: usize,
    pub scriptlet_rules: usize,
    pub webkit_compiled_rules: usize,
    pub cached_lists: usize,
    pub custom_rules: usize,
}

/// Compiled WebKit Content Blocker JSON output + stats.
#[derive(Debug, Clone)]
pub struct CompiledWebKitRules {
    pub rules_json: String,
    pub stats: AdblockStats,
}

/// Parsed collection of ABP, uBlock Origin, and hosts-format filter rules.
#[derive(Debug, Clone, Default)]
pub struct AdblockRuleSet {
    pub network_rules: Vec<NetworkRule>,
    pub cosmetic_rules: Vec<CosmeticRule>,
    pub cosmetic_exceptions: HashSet<String>,
    pub scriptlets: Vec<ScriptletRule>,
    seen_network: HashSet<String>,
    seen_cosmetic: HashSet<String>,
    seen_scriptlets: HashSet<String>,
}

impl AdblockRuleSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a rule set seeded with Zenko Shield's built-in declarative network, YouTube,
    /// cosmetic, and scriptlet rules for the chosen protection level.
    pub fn with_builtins(level: AdblockLevel) -> Self {
        Self::with_builtins_and_options(level, true)
    }

    /// Creates a built-in rule set with explicit cookie-consent banner blocking toggle.
    pub fn with_builtins_and_options(level: AdblockLevel, cookie_banner_block: bool) -> Self {
        let mut set = Self::new();
        for domain in ZBROWSER_TRACKER_DOMAINS {
            // Keep broad Google root hosts scoped away from YouTube while surgical paths
            // (`pagead/`, `googleads.g.doubleclick.net`, etc.) block YouTube ad calls cleanly.
            let mut rule = NetworkRule {
                raw: format!("||{domain}^$third-party"),
                domain: (*domain).to_ascii_lowercase(),
                path_prefix: String::new(),
                exception: false,
                third_party_only: true,
                first_party_only: false,
                if_domains: Vec::new(),
                unless_domains: Vec::new(),
                resource_types: Vec::new(),
            };
            if crate::constants::ZBROWSER_YOUTUBE_ANTI_ADBLOCK_SENSITIVE_DOMAINS.contains(domain) {
                rule.unless_domains = vec![
                    "youtube.com".into(),
                    "youtu.be".into(),
                    "youtube-nocookie.com".into(),
                ];
            }
            set.push_network_rule(rule);
        }
        for entry in ZBROWSER_ADBLOCK_EXTRA_AD_DOMAINS {
            set.add_builtin_host_or_path(entry, true);
        }
        if level == AdblockLevel::Aggressive {
            for entry in ZBROWSER_ADBLOCK_AGGRESSIVE_DOMAINS {
                set.add_builtin_host_or_path(entry, true);
            }
        }
        set.parse_list(ZBROWSER_ADBLOCK_BUILTIN_ABP_RULES);
        if cookie_banner_block {
            set.parse_list(ZBROWSER_COOKIE_BANNER_BUILTIN_RULES);
        }
        set
    }

    fn add_builtin_host_or_path(&mut self, entry: &str, third_party_only: bool) {
        let (domain, path_prefix) = match entry.split_once('/') {
            Some((d, p)) => (d.to_ascii_lowercase(), format!("/{p}")),
            None => (entry.to_ascii_lowercase(), String::new()),
        };
        if !is_valid_domain_token(&domain) {
            return;
        }
        self.push_network_rule(NetworkRule {
            raw: format!("||{entry}^"),
            domain,
            path_prefix,
            exception: false,
            third_party_only,
            first_party_only: false,
            if_domains: Vec::new(),
            unless_domains: Vec::new(),
            resource_types: Vec::new(),
        });
    }

    fn push_network_rule(&mut self, rule: NetworkRule) {
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            rule.exception,
            rule.domain,
            rule.path_prefix,
            rule.third_party_only,
            rule.first_party_only,
            rule.if_domains.join(","),
            rule.unless_domains.join(","),
        );
        if self.seen_network.insert(key) {
            self.network_rules.push(rule);
        }
    }

    /// Parses a multi-line ABP, uBlock Origin, or `/etc/hosts` filter list deterministically
    /// (zero regex). Returns the number of valid rules ingested from `raw`.
    pub fn parse_list(&mut self, raw: &str) -> usize {
        let mut added = 0usize;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || trimmed.starts_with('!')
                || trimmed.starts_with('[')
                || (trimmed.starts_with('#')
                    && !trimmed.starts_with("##")
                    && !trimmed.starts_with("#@#"))
            {
                continue;
            }
            if self.parse_single_line(trimmed) {
                added += 1;
            }
        }
        added
    }

    fn parse_single_line(&mut self, line: &str) -> bool {
        // 1. Cosmetic exception `#@#`
        if let Some((_, selector)) = line.split_once("#@#") {
            let sel = selector.trim();
            if !sel.is_empty() && is_safe_css_selector(sel) {
                self.cosmetic_exceptions.insert(sel.to_string());
                return true;
            }
            return false;
        }

        // 2. Cosmetic hiding or uBO scriptlet (`##+js(...)`)
        if let Some((domains_part, body)) = line.split_once("##") {
            let body = body.trim();
            if body.is_empty() {
                return false;
            }
            if let Some(js_call) = body
                .strip_prefix("+js(")
                .and_then(|s| s.strip_suffix(')'))
            {
                return self.parse_scriptlet(domains_part, js_call);
            }
            // Skip procedural pseudo-filters (`:style(`, `:remove(`, `:upward(`) that WebKit CSS doesn't parse
            if body.contains(":style(")
                || body.contains(":remove(")
                || body.contains(":upward(")
                || body.contains(":matches-css(")
                || body.contains(":xpath(")
                || !is_safe_css_selector(body)
            {
                return false;
            }
            let (if_domains, unless_domains) = parse_domain_csv(domains_part);
            if !if_domains.is_empty() && !unless_domains.is_empty() {
                return false;
            }
            let dedup_key = format!(
                "{}|{}|{}",
                if_domains.join(","),
                unless_domains.join(","),
                body
            );
            if self.seen_cosmetic.insert(dedup_key) {
                self.cosmetic_rules.push(CosmeticRule {
                    selector: body.to_string(),
                    if_domains,
                    unless_domains,
                });
                return true;
            }
            return false;
        }

        // 3. `/etc/hosts` format (`0.0.0.0 ads.example.com` or `127.0.0.1 tracker.example.com`)
        if line.starts_with("0.0.0.0 ")
            || line.starts_with("0.0.0.0\t")
            || line.starts_with("127.0.0.1 ")
            || line.starts_with("127.0.0.1\t")
        {
            let rest = line.split_whitespace().nth(1).unwrap_or("");
            let host = rest.split('#').next().unwrap_or("").trim().to_ascii_lowercase();
            if is_valid_domain_token(&host) && host != "localhost" && host != "local" {
                self.push_network_rule(NetworkRule {
                    raw: format!("||{host}^"),
                    domain: host,
                    path_prefix: String::new(),
                    exception: false,
                    third_party_only: false,
                    first_party_only: false,
                    if_domains: Vec::new(),
                    unless_domains: Vec::new(),
                    resource_types: Vec::new(),
                });
                return true;
            }
            return false;
        }

        // 4. ABP/uBO network rule (`||domain^$options` or `@@||domain^$options`)
        let (exception, body) = match line.strip_prefix("@@") {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let Some(after_anchor) = body.strip_prefix("||") else {
            return false;
        };
        let (pattern, options_str) = match after_anchor.split_once('$') {
            Some((p, o)) => (p.trim(), Some(o.trim())),
            None => (after_anchor.trim(), None),
        };
        if pattern.is_empty() || pattern.contains('*') && !pattern.contains('/') {
            return false;
        }

        // Split `domain^/path` or `domain/path` or `domain^`
        let clean_pat = pattern.trim_end_matches('^');
        let (dom_raw, path_raw) = match clean_pat.find(['/', '^']) {
            Some(idx) => {
                let d = &clean_pat[..idx];
                let p = clean_pat[idx..].trim_start_matches('^');
                let p_clean = p.split('*').next().unwrap_or(p);
                (d, p_clean)
            }
            None => (clean_pat, ""),
        };
        let domain = dom_raw.trim().to_ascii_lowercase();
        if !is_valid_domain_token(&domain) {
            return false;
        }
        let mut rule = NetworkRule {
            raw: line.to_string(),
            domain,
            path_prefix: path_raw.to_string(),
            exception,
            third_party_only: false,
            first_party_only: false,
            if_domains: Vec::new(),
            unless_domains: Vec::new(),
            resource_types: Vec::new(),
        };

        if let Some(opts) = options_str {
            for opt in opts.split(',').map(str::trim).filter(|s| !s.is_empty()) {
                match opt {
                    "third-party" | "3p" => rule.third_party_only = true,
                    "~third-party" | "first-party" | "1p" => rule.first_party_only = true,
                    "script" => push_unique(&mut rule.resource_types, "script"),
                    "image" => push_unique(&mut rule.resource_types, "image"),
                    "stylesheet" | "css" => push_unique(&mut rule.resource_types, "style-sheet"),
                    "xmlhttprequest" | "xhr" | "fetch" => {
                        push_unique(&mut rule.resource_types, "raw");
                    }
                    "subdocument" | "frame" => {
                        push_unique(&mut rule.resource_types, "document");
                    }
                    "font" => push_unique(&mut rule.resource_types, "font"),
                    "media" => push_unique(&mut rule.resource_types, "media"),
                    "popup" => push_unique(&mut rule.resource_types, "popup"),
                    "important" | "all" | "match-case" | "document" => {}
                    other if other.starts_with("domain=") => {
                        let doms = &other["domain=".len()..];
                        let (ifs, unless) = parse_pipe_domains(doms);
                        rule.if_domains.extend(ifs);
                        rule.unless_domains.extend(unless);
                    }
                    // Skip unsupported uBO modifier rules (`redirect=`, `removeparam=`, `csp=`)
                    // so we never over-block legitimate assets when modifier semantics differ.
                    other
                        if other.starts_with("redirect")
                            || other.starts_with("removeparam")
                            || other.starts_with("csp=")
                            || other.starts_with("replace=")
                            || other == "badfilter" =>
                    {
                        return false;
                    }
                    _ => {}
                }
            }
        }
        // WebKit Content Blocker rejects rules with both `if-domain` and `unless-domain`.
        if !rule.if_domains.is_empty() && !rule.unless_domains.is_empty() {
            rule.unless_domains.clear();
        }
        self.push_network_rule(rule);
        true
    }

    fn parse_scriptlet(&mut self, domains_part: &str, js_call: &str) -> bool {
        let mut parts = js_call.split(',').map(str::trim);
        let Some(name_raw) = parts.next() else {
            return false;
        };
        let kind = match name_raw {
            "json-prune" | "trusted-json-prune" => ScriptletKind::JsonPrune,
            "set-constant" | "set" => ScriptletKind::SetConstant,
            "abort-on-property-read" | "aopr" => ScriptletKind::AbortOnPropertyRead,
            _ => return false,
        };
        let args: Vec<String> = parts
            .filter(|a| !a.is_empty())
            .map(|a| a.trim_matches('\'').trim_matches('"').to_string())
            .collect();
        if args.is_empty() {
            return false;
        }
        let (if_domains, _) = parse_domain_csv(domains_part);
        if if_domains.is_empty() {
            return false;
        }
        let key = format!("{:?}|{}|{}", kind, if_domains.join(","), args.join(","));
        if self.seen_scriptlets.insert(key) {
            self.scriptlets.push(ScriptletRule {
                domains: if_domains,
                kind,
                args,
            });
            return true;
        }
        false
    }

    /// Compiles this rule set into a WebKit2GTK `WebKitUserContentFilter` JSON array,
    /// keeping block rules first, cosmetic rules second, and exception / allowlist
    /// `ignore-previous-rules` LAST (as mandated by WebKit's Content Extensions engine).
    pub fn compile_webkit_content_blocker_json(
        &self,
        allowlist: &[String],
        max_rules: usize,
        cached_lists: usize,
        custom_rules: usize,
    ) -> CompiledWebKitRules {
        let cap = max_rules.clamp(256, ZBROWSER_ADBLOCK_MAX_WEBKIT_RULES);
        let mut out: Vec<Value> = Vec::with_capacity(self.network_rules.len().min(cap) + 32);

        let mut net_count = 0usize;
        let mut exc_count = 0usize;

        // 1. Network block rules FIRST
        for rule in &self.network_rules {
            if rule.exception {
                continue;
            }
            if out.len() + 64 >= cap {
                break;
            }
            if let Some(v) = compile_network_rule_webkit_json(rule) {
                out.push(v);
                net_count += 1;
            }
        }

        // 2. Native C++ `css-display-none` cosmetic rules SECOND (batched by domain scope)
        let mut global_selectors: Vec<&str> = Vec::new();
        let mut domain_groups: BTreeMap<Vec<String>, Vec<&str>> = BTreeMap::new();
        let mut unless_groups: BTreeMap<Vec<String>, Vec<&str>> = BTreeMap::new();
        let mut cosmetic_count = 0usize;

        for rule in &self.cosmetic_rules {
            if self.cosmetic_exceptions.contains(&rule.selector) {
                continue;
            }
            cosmetic_count += 1;
            if !rule.if_domains.is_empty() {
                domain_groups
                    .entry(rule.if_domains.clone())
                    .or_default()
                    .push(rule.selector.as_str());
            } else if !rule.unless_domains.is_empty() {
                unless_groups
                    .entry(rule.unless_domains.clone())
                    .or_default()
                    .push(rule.selector.as_str());
            } else {
                global_selectors.push(rule.selector.as_str());
            }
        }

        for chunk in global_selectors.chunks(40) {
            if out.len() + 32 >= cap {
                break;
            }
            out.push(json!({
                "trigger": { "url-filter": "^https?://" },
                "action": {
                    "type": "css-display-none",
                    "selector": chunk.join(", "),
                }
            }));
        }
        for (domains, sels) in domain_groups {
            let wk_doms: Vec<String> = domains.iter().map(|d| format!("*{d}")).collect();
            for chunk in sels.chunks(32) {
                if out.len() + 32 >= cap {
                    break;
                }
                out.push(json!({
                    "trigger": {
                        "url-filter": "^https?://",
                        "if-domain": wk_doms,
                    },
                    "action": {
                        "type": "css-display-none",
                        "selector": chunk.join(", "),
                    }
                }));
            }
        }
        for (domains, sels) in unless_groups {
            let wk_doms: Vec<String> = domains.iter().map(|d| format!("*{d}")).collect();
            for chunk in sels.chunks(32) {
                if out.len() + 32 >= cap {
                    break;
                }
                out.push(json!({
                    "trigger": {
                        "url-filter": "^https?://",
                        "unless-domain": wk_doms,
                    },
                    "action": {
                        "type": "css-display-none",
                        "selector": chunk.join(", "),
                    }
                }));
            }
        }

        // 3. Exception rules & user site allowlist LAST (`ignore-previous-rules`)
        for rule in &self.network_rules {
            if !rule.exception || out.len() + 4 >= cap {
                continue;
            }
            if let Some(v) = compile_network_rule_webkit_json(rule) {
                out.push(v);
                exc_count += 1;
            }
        }
        let clean_allow: Vec<String> = allowlist
            .iter()
            .map(|d| normalize_host_token(d))
            .filter(|d| is_valid_domain_token(d))
            .map(|d| format!("*{d}"))
            .collect();
        if !clean_allow.is_empty() && out.len() < cap {
            out.push(json!({
                "trigger": {
                    "url-filter": ".*",
                    "if-domain": clean_allow,
                },
                "action": { "type": "ignore-previous-rules" }
            }));
            exc_count += 1;
        }

        let webkit_compiled_rules = out.len();
        let rules_json = serde_json::to_string(&out).unwrap_or_else(|_| "[]".into());
        CompiledWebKitRules {
            rules_json,
            stats: AdblockStats {
                network_rules: net_count,
                exception_rules: exc_count,
                cosmetic_rules: cosmetic_count,
                scriptlet_rules: self.scriptlets.len(),
                webkit_compiled_rules,
                cached_lists,
                custom_rules,
            },
        }
    }

    /// Compiles a TrustedHTML-safe `DOCUMENT_START` Shield user script implementing:
    /// 1. Parsed uBO `json-prune`, `set-constant`, and `abort-on-property-read` scriptlets.
    /// 2. Dedicated YouTube Ad Shield (when `youtube_shield` is `true`):
    ///    - `Object.defineProperty` traps on `ytInitialPlayerResponse` and `ytInitialData`
    ///    - Fast-path `JSON.parse` and `Response.prototype.json` ad-node pruning
    ///    - Event-driven `MutationObserver` SSAI/residual ad instant seek + mute recovery
    ///    - Enforcement popup cleanup & live telemetry back to `zenkoShield`.
    pub fn compile_shield_script(&self, youtube_shield: bool, allowlist: &[String]) -> String {
        let allow_clean: Vec<String> = allowlist
            .iter()
            .map(|d| normalize_host_token(d))
            .filter(|d| is_valid_domain_token(d))
            .collect();

        // Collect all JSON prune paths targeted at YouTube from parsed uAssets/custom scriptlets
        let mut extra_prune_paths: BTreeSet<String> = BTreeSet::new();
        let mut generic_scriptlets: Vec<Value> = Vec::new();
        for sc in &self.scriptlets {
            let is_yt = sc.domains.iter().any(|d| d.ends_with("youtube.com") || d == "youtu.be");
            if sc.kind == ScriptletKind::JsonPrune && is_yt {
                for arg in &sc.args {
                    for tok in arg.split_whitespace() {
                        if !tok.is_empty() && tok.len() <= 96 {
                            extra_prune_paths.insert(tok.to_string());
                        }
                    }
                }
            } else {
                generic_scriptlets.push(json!({
                    "domains": sc.domains,
                    "kind": sc.kind,
                    "args": sc.args,
                }));
            }
        }

        let cfg_json = serde_json::to_string(&json!({
            "yt": youtube_shield,
            "allow": allow_clean,
            "ytPrunePaths": extra_prune_paths.into_iter().collect::<Vec<_>>(),
            "scriptlets": generic_scriptlets,
            "handler": ZBROWSER_SHIELD_MSG_HANDLER,
        }))
        .unwrap_or_else(|_| "{}".into());

        format!(
            r#"(() => {{
  if (window.__zenkoShieldActive) return;
  const CFG = {cfg_json};
  const host = String((location && location.hostname) || '').toLowerCase();
  if (!host || location.protocol === 'zenko:' || location.protocol === 'about:') return;

  function hostMatches(h, dom) {{
    return h === dom || (h.length > dom.length && h.endsWith('.' + dom));
  }}
  if (Array.isArray(CFG.allow) && CFG.allow.some((d) => hostMatches(host, d))) return;

  const isYouTube = hostMatches(host, 'youtube.com')
    || hostMatches(host, 'youtu.be')
    || hostMatches(host, 'youtube-nocookie.com');
  const runYouTubeShield = isYouTube && Boolean(CFG.yt);

  // Filter matching domain scriptlets first so 99% of pages & iframes exit in <0.01ms
  // without allocating closures or wrapping Function.prototype.toString.
  const matchingScriptlets = [];
  if (Array.isArray(CFG.scriptlets)) {{
    for (const sc of CFG.scriptlets) {{
      if (Array.isArray(sc.domains) && sc.domains.some((d) => hostMatches(host, d))) {{
        matchingScriptlets.push(sc);
      }}
    }}
  }}
  if (!runYouTubeShield && matchingScriptlets.length === 0) return;

  window.__zenkoShieldActive = true;

  let pendingCount = 0;
  let flushTimer = 0;
  function reportBlocked(n, kind) {{
    if (!n || n <= 0) return;
    pendingCount += n;
    if (flushTimer) return;
    flushTimer = setTimeout(() => {{
      const batch = pendingCount;
      pendingCount = 0;
      flushTimer = 0;
      try {{
        const mh = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers[CFG.handler];
        if (mh && typeof mh.postMessage === 'function') {{
          mh.postMessage({{ count: batch, kind: kind || 'shield', host }});
        }}
      }} catch (_) {{}}
    }}, 350);
  }}

  function deletePath(obj, dotPath) {{
    if (!obj || typeof obj !== 'object') return false;
    const parts = String(dotPath || '').split('.');
    let cur = obj;
    for (let i = 0; i < parts.length - 1; i += 1) {{
      if (!cur || typeof cur !== 'object') return false;
      cur = cur[parts[i]];
    }}
    const leaf = parts[parts.length - 1];
    if (cur && typeof cur === 'object' && Object.prototype.hasOwnProperty.call(cur, leaf)) {{
      delete cur[leaf];
      return true;
    }}
    return false;
  }}

  // Apply parsed generic uBO scriptlets (`set-constant`, `abort-on-property-read`, `json-prune`)
  const activePrunePaths = [];
  for (const sc of matchingScriptlets) {{
    if (sc.kind === 'json_prune') {{
      for (const a of (sc.args || [])) {{
        for (const tok of String(a).split(/\s+/)) {{
          if (tok) activePrunePaths.push(tok);
        }}
      }}
    }} else if (sc.kind === 'set_constant' && sc.args && sc.args.length >= 2) {{
      const prop = String(sc.args[0]);
      const valRaw = String(sc.args[1]);
      const val = valRaw === 'undefined' ? undefined
        : valRaw === 'false' ? false
        : valRaw === 'true' ? true
        : valRaw === 'null' ? null
        : valRaw === 'emptyArr' ? []
        : valRaw === 'emptyObj' ? {{}}
        : valRaw === 'noopFunc' ? (() => {{}})
        : valRaw === '0' ? 0 : valRaw;
      if (!prop.includes('.')) {{
        try {{
          Object.defineProperty(window, prop, {{ get: () => val, set: () => {{}}, configurable: true }});
        }} catch (_) {{}}
      }}
    }} else if (sc.kind === 'abort_on_property_read' && sc.args && sc.args[0]) {{
      const prop = String(sc.args[0]);
      if (!prop.includes('.')) {{
        try {{
          Object.defineProperty(window, prop, {{
            get: () => {{ throw new ReferenceError('zenko-shield'); }},
            set: () => {{}},
            configurable: true,
          }});
        }} catch (_) {{}}
      }}
    }}
  }}

  if (!runYouTubeShield && activePrunePaths.length === 0) return;

  // Preserve native-like Function.prototype.toString only when we actually wrap native APIs.
  const origToStr = Function.prototype.toString;
  const fnAlias = new WeakMap();
  function wrapNative(fn, orig) {{
    try {{
      fnAlias.set(fn, orig);
      Object.defineProperty(fn, 'name', {{ value: orig.name || '', configurable: true }});
      Object.defineProperty(fn, 'length', {{ value: orig.length || 0, configurable: true }});
    }} catch (_) {{}}
    return fn;
  }}
  try {{
    const prevToStr = Function.prototype.toString;
    const shieldToStr = function toString() {{
      const orig = fnAlias.get(this);
      return orig ? origToStr.call(orig) : prevToStr.call(this);
    }};
    fnAlias.set(shieldToStr, origToStr);
    Object.defineProperty(Function.prototype, 'toString', {{
      value: shieldToStr,
      writable: true,
      configurable: true,
    }});
  }} catch (_) {{}}

  if (!runYouTubeShield) {{
    const origParse = JSON.parse;
    JSON.parse = wrapNative(function parse() {{
      const parsed = origParse.apply(this, arguments);
      let hits = 0;
      for (let i = 0; i < activePrunePaths.length; i += 1) {{
        if (deletePath(parsed, activePrunePaths[i])) hits += 1;
      }}
      if (hits > 0) reportBlocked(hits, 'json_prune');
      return parsed;
    }}, origParse);
    return;
  }}

  // ─── Zenko YouTube Ad Shield (uAssets json-prune + Shorts/Feed scrub + SSAI Skip) ───
  const AD_KEYS = new Set([
    'adPlacements',
    'playerAds',
    'adSlots',
    'adBreakParams',
    'adBreakHeartbeatParams',
    'adThrottlingParameters',
    'enforcementMessageViewModel',
    'adSlotRenderer',
    'promotedSparklesWebRenderer',
    'promotedSparklesTextSearchRenderer',
    'inFeedAdLayoutRenderer',
    'displayAdRenderer',
    'bannerPromoRenderer',
    'statementBannerRenderer',
    'brandVideoSingletonRenderer',
    'brandVideoShelfRenderer',
    'actionCompanionAdRenderer',
    'playerLegacyDesktopWatchAdsRenderer',
  ]);
  const AD_MARKERS = [
    '"adPlacements"',
    '"playerAds"',
    '"adSlots"',
    '"adSlotRenderer"',
    '"adBreakHeartbeatParams"',
    '"enforcementMessageViewModel"',
    '"promotedSparkles',
    '"inFeedAdLayoutRenderer"',
    '"displayAdRenderer"',
    '"adClientParams"',
  ];
  const EXTRA_YT_PATHS = Array.isArray(CFG.ytPrunePaths) ? CFG.ytPrunePaths : [];

  function isSponsoredEntry(item) {{
    if (!item || typeof item !== 'object') return false;
    if (
      item.adSlotRenderer ||
      item.promotedSparklesWebRenderer ||
      item.promotedSparklesTextSearchRenderer ||
      item.inFeedAdLayoutRenderer ||
      item.displayAdRenderer ||
      item.bannerPromoRenderer ||
      item.statementBannerRenderer ||
      item.brandVideoSingletonRenderer ||
      item.brandVideoShelfRenderer ||
      item.actionCompanionAdRenderer ||
      item.mealbarPromoRenderer
    ) {{
      return true;
    }}
    if (item.richItemRenderer && item.richItemRenderer.content && item.richItemRenderer.content.adSlotRenderer) {{
      return true;
    }}
    if (item.command && item.command.reelWatchEndpoint && item.command.reelWatchEndpoint.adClientParams) {{
      return true;
    }}
    return false;
  }}

  function pruneYtPayload(root) {{
    if (!root || typeof root !== 'object') return 0;
    let removed = 0;
    for (let i = 0; i < EXTRA_YT_PATHS.length; i += 1) {{
      if (deletePath(root, EXTRA_YT_PATHS[i])) removed += 1;
    }}
    const stack = [root];
    const seen = new WeakSet();
    let steps = 0;
    while (stack.length > 0 && steps < 6000) {{
      const cur = stack.pop();
      steps += 1;
      if (!cur || typeof cur !== 'object' || seen.has(cur)) continue;
      seen.add(cur);
      if (Array.isArray(cur)) {{
        for (let i = cur.length - 1; i >= 0; i -= 1) {{
          const el = cur[i];
          if (isSponsoredEntry(el)) {{
            cur.splice(i, 1);
            removed += 1;
          }} else if (el && typeof el === 'object') {{
            stack.push(el);
          }}
        }}
        continue;
      }}
      const keys = Object.keys(cur);
      for (let i = 0; i < keys.length; i += 1) {{
        const k = keys[i];
        if (AD_KEYS.has(k)) {{
          const val = cur[k];
          if (val !== undefined && (!Array.isArray(val) || val.length > 0)) {{
            removed += 1;
          }}
          delete cur[k];
          continue;
        }}
        const next = cur[k];
        if (next && typeof next === 'object') {{
          stack.push(next);
        }}
      }}
    }}
    if (removed > 0) reportBlocked(removed, 'youtube_json_prune');
    return removed;
  }}

  function hasAdMarker(text) {{
    if (typeof text !== 'string' || text.length < 24) return false;
    for (let i = 0; i < AD_MARKERS.length; i += 1) {{
      if (text.includes(AD_MARKERS[i])) return true;
    }}
    return false;
  }}

  // 1. Trap initial inline HTML assignments (`ytInitialPlayerResponse`, `ytInitialData`)
  for (const propName of ['ytInitialPlayerResponse', 'ytInitialData']) {{
    try {{
      let stored = window[propName];
      if (stored && typeof stored === 'object') pruneYtPayload(stored);
      Object.defineProperty(window, propName, {{
        configurable: true,
        enumerable: true,
        get() {{ return stored; }},
        set(val) {{
          if (val && typeof val === 'object') pruneYtPayload(val);
          stored = val;
        }},
      }});
    }} catch (_) {{}}
  }}

  // 2. Fast-path JSON.parse hook (catches XHR, fetch().text() -> JSON.parse, ytcfg)
  try {{
    const origParse = JSON.parse;
    JSON.parse = wrapNative(function parse(text, reviver) {{
      const parsed = origParse.apply(this, arguments);
      if (hasAdMarker(text)) {{
        pruneYtPayload(parsed);
      }}
      return parsed;
    }}, origParse);
  }} catch (_) {{}}

  // 3. Response.prototype.json hook (catches SPA fetch('/youtubei/v1/player|next|browse|search|reel'))
  try {{
    if (typeof Response !== 'undefined' && Response.prototype && typeof Response.prototype.json === 'function') {{
      const origRespJson = Response.prototype.json;
      Response.prototype.json = wrapNative(function json() {{
        const u = String(this && this.url || '');
        const p = origRespJson.apply(this, arguments);
        if (!u || u.includes('/youtubei/v1/') || u.includes('youtube.com')) {{
          return p.then((data) => {{
            if (data && typeof data === 'object') pruneYtPayload(data);
            return data;
          }});
        }}
        return p;
      }}, origRespJson);
    }}
  }} catch (_) {{}}

  // 4. Coalesced, player-scoped SSAI / residual ad neutralizer + enforcement dialog cleanup.
  // Never runs synchronous full-DOM queries on every YouTube progress/control class mutation.
  let adActive = false;
  let savedMuted = false;
  let lastSkipTs = 0;
  let checkTimer = 0;
  let watchedPlayer = null;
  let playerObs = null;

  function checkPlayerAdState() {{
    checkTimer = 0;
    try {{
      const enf = document.querySelector('ytd-enforcement-message-view-model');
      if (enf) {{
        const dlg = enf.closest('tp-yt-paper-dialog') || enf;
        if (dlg && dlg.parentNode) dlg.parentNode.removeChild(dlg);
        const bd = document.querySelector('tp-yt-iron-overlay-backdrop');
        if (bd && bd.parentNode) bd.parentNode.removeChild(bd);
        const v = document.querySelector('video.html5-main-video');
        if (v && v.paused) v.play().catch(() => {{}});
        reportBlocked(1, 'youtube_enforcement_dismiss');
      }}

      const player = (watchedPlayer && watchedPlayer.isConnected)
        ? watchedPlayer
        : document.querySelector('#movie_player, .html5-video-player');
      if (!player) return;
      bindPlayerClassObserver(player);

      const showing = player.classList.contains('ad-showing') || player.classList.contains('ad-interrupting');
      const video = player.querySelector('video');
      if (showing) {{
        if (!adActive && video) {{
          savedMuted = Boolean(video.muted);
          adActive = true;
        }}
        if (video) {{
          video.muted = true;
          if (Number.isFinite(video.duration) && video.duration > 0 && video.duration < 3600) {{
            if (video.currentTime < video.duration - 0.15) {{
              video.currentTime = video.duration;
            }}
          }}
          if (video.playbackRate < 8) {{
            try {{ video.playbackRate = 16; }} catch (_) {{}}
          }}
        }}
        const skipBtn = player.querySelector(
          '.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-ad-skip-button-slot button, .ytp-ad-overlay-close-button'
        );
        if (skipBtn && typeof skipBtn.click === 'function') {{
          skipBtn.click();
        }}
        const now = Date.now();
        if (now - lastSkipTs > 1500) {{
          lastSkipTs = now;
          reportBlocked(1, 'youtube_ssai_skip');
        }}
      }} else if (adActive) {{
        adActive = false;
        if (video) {{
          video.muted = savedMuted;
          if (video.playbackRate > 4) {{
            try {{ video.playbackRate = 1; }} catch (_) {{}}
          }}
        }}
      }}
    }} catch (_) {{}}
  }}

  function scheduleCheck(delayMs) {{
    if (checkTimer) return;
    checkTimer = setTimeout(checkPlayerAdState, delayMs);
  }}

  function bindPlayerClassObserver(player) {{
    if (!player || watchedPlayer === player) return;
    watchedPlayer = player;
    if (playerObs) {{
      try {{ playerObs.disconnect(); }} catch (_) {{}}
    }}
    playerObs = new MutationObserver(() => scheduleCheck(25));
    playerObs.observe(player, {{ attributes: true, attributeFilter: ['class'] }});
  }}

  function attachPlayerObserver() {{
    const root = document.body || document.documentElement;
    if (!root) return;
    checkPlayerAdState();
    const mountObs = new MutationObserver((records) => {{
      if (watchedPlayer && watchedPlayer.isConnected) {{
        for (let i = 0; i < records.length; i++) {{
          const added = records[i].addedNodes;
          for (let j = 0; j < added.length; j++) {{
            const n = added[j];
            if (n && n.nodeType === 1) {{
              const tag = String(n.tagName || '').toUpperCase();
              if (tag === 'TP-YT-PAPER-DIALOG' || tag === 'YTD-ENFORCEMENT-MESSAGE-VIEW-MODEL') {{
                scheduleCheck(60);
                return;
              }}
            }}
          }}
        }}
        return;
      }}
      scheduleCheck(140);
    }});
    mountObs.observe(root, {{ subtree: false, childList: true }});
    window.addEventListener('yt-navigate-finish', () => scheduleCheck(120), {{ passive: true }});
  }}

  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', attachPlayerObserver, {{ once: true }});
  }} else {{
    attachPlayerObserver();
  }}
}})();"#,
        )
    }
}

/// Fast pure-Rust tokenized request matcher (Brave `adblock-rust` inspired, zero regex).
#[derive(Debug, Clone, Default)]
pub struct AdblockEngine {
    blocked_hosts: HashSet<String>,
    exception_hosts: HashSet<String>,
    path_block_rules: Vec<NetworkRule>,
    path_exception_rules: Vec<NetworkRule>,
    allowlist_hosts: HashSet<String>,
}

impl AdblockEngine {
    pub fn from_ruleset(ruleset: &AdblockRuleSet, allowlist: &[String]) -> Self {
        let mut engine = Self::default();
        for dom in allowlist {
            let clean = normalize_host_token(dom);
            if is_valid_domain_token(&clean) {
                engine.allowlist_hosts.insert(clean);
            }
        }
        for rule in &ruleset.network_rules {
            let is_simple_host = rule.path_prefix.is_empty()
                && rule.if_domains.is_empty()
                && rule.unless_domains.is_empty()
                && rule.resource_types.is_empty()
                && !rule.third_party_only
                && !rule.first_party_only;
            if is_simple_host {
                if rule.exception {
                    engine.exception_hosts.insert(rule.domain.clone());
                } else {
                    engine.blocked_hosts.insert(rule.domain.clone());
                }
            } else if rule.exception {
                engine.path_exception_rules.push(rule.clone());
            } else {
                engine.path_block_rules.push(rule.clone());
            }
        }
        engine
    }

    /// Evaluates an outgoing HTTP(S) request against compiled network and exception rules.
    pub fn check_network_request(
        &self,
        url: &str,
        source_host: &str,
        resource_type: &str,
    ) -> AdblockMatch {
        let Some((req_host, req_path)) = split_url_host_and_path(url) else {
            return AdblockMatch::Allowed;
        };
        let src = normalize_host_token(source_host);
        if !src.is_empty() && matches_any_domain_suffix(&src, &self.allowlist_hosts) {
            return AdblockMatch::ExceptionAllowed {
                rule: format!("allowlist:{src}"),
            };
        }
        let is_third_party = !src.is_empty() && !same_site_approx(&req_host, &src);

        // 1. Check exception rules first (highest precedence)
        if matches_any_domain_suffix(&req_host, &self.exception_hosts) {
            return AdblockMatch::ExceptionAllowed {
                rule: format!("@@||{req_host}^"),
            };
        }
        for rule in &self.path_exception_rules {
            if network_rule_matches(rule, &req_host, req_path, &src, is_third_party, resource_type)
            {
                return AdblockMatch::ExceptionAllowed {
                    rule: rule.raw.clone(),
                };
            }
        }

        // 2. Check fast O(1) domain suffix block table
        if matches_any_domain_suffix(&req_host, &self.blocked_hosts) {
            return AdblockMatch::Blocked {
                rule: format!("||{req_host}^"),
            };
        }

        // 3. Check scoped/path network block rules
        for rule in &self.path_block_rules {
            if network_rule_matches(rule, &req_host, req_path, &src, is_third_party, resource_type)
            {
                return AdblockMatch::Blocked {
                    rule: rule.raw.clone(),
                };
            }
        }
        AdblockMatch::Allowed
    }
}

/// Loads user-defined custom ABP/uBO rules from `<data_dir>/adblock_custom.txt`.
pub fn load_custom_adblock_rules(data_dir: &Path) -> String {
    let path = data_dir.join(ZBROWSER_ADBLOCK_CUSTOM_RULES_FILENAME);
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Persists user-defined custom ABP/uBO rules atomically (`0o600`).
pub fn save_custom_adblock_rules(data_dir: &Path, raw: &str) -> Result<()> {
    let path = data_dir.join(ZBROWSER_ADBLOCK_CUSTOM_RULES_FILENAME);
    write_owner_only_atomic(&path, raw.as_bytes())
}

/// Directory storing downloaded upstream community filter lists (`<data_dir>/adblock_lists/`).
pub fn adblock_lists_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(ZBROWSER_ADBLOCK_LISTS_DIR)
}

/// Saves a downloaded community filter list atomically (`0o600`).
pub fn save_cached_filter_list(data_dir: &Path, filename: &str, content: &str) -> Result<PathBuf> {
    let dir = adblock_lists_dir(data_dir);
    std::fs::create_dir_all(&dir)?;
    let safe_name: String = filename
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-' || *c == '.')
        .collect();
    let path = dir.join(if safe_name.is_empty() {
        "list.txt".to_string()
    } else {
        safe_name
    });
    write_owner_only_atomic(&path, content.as_bytes())?;
    Ok(path)
}

/// Loads all cached community lists + custom rules on top of Zenko Shield's built-in rules.
/// Returns `(ruleset, cached_lists_count, custom_rules_count)`.
pub fn build_active_adblock_ruleset(
    data_dir: &Path,
    level: AdblockLevel,
) -> (AdblockRuleSet, usize, usize) {
    build_active_adblock_ruleset_with_options(data_dir, level, true)
}

/// Loads all cached community lists + custom rules with explicit cookie-banner toggle.
pub fn build_active_adblock_ruleset_with_options(
    data_dir: &Path,
    level: AdblockLevel,
    cookie_banner_block: bool,
) -> (AdblockRuleSet, usize, usize) {
    let mut set = AdblockRuleSet::with_builtins_and_options(level, cookie_banner_block);
    let mut cached_lists = 0usize;

    let lists_dir = adblock_lists_dir(data_dir);
    for src in ZBROWSER_ADBLOCK_LIST_SOURCES {
        let path = lists_dir.join(src.filename);
        if let Ok(raw) = std::fs::read_to_string(&path)
            && !raw.trim().is_empty()
        {
            set.parse_list(&raw);
            cached_lists += 1;
        }
    }

    let custom_raw = load_custom_adblock_rules(data_dir);
    let custom_rules = match custom_raw.trim().is_empty() {
        true => 0,
        false => set.parse_list(&custom_raw),
    };

    (set, cached_lists, custom_rules)
}

fn compile_network_rule_webkit_json(rule: &NetworkRule) -> Option<Value> {
    let escaped_dom = escape_webkit_regex(&rule.domain);
    let url_filter = if rule.path_prefix.is_empty() {
        format!("^https?://([^/]+\\.)?{escaped_dom}[:/]")
    } else {
        let escaped_path = escape_webkit_regex(&rule.path_prefix);
        format!("^https?://([^/]+\\.)?{escaped_dom}{escaped_path}")
    };

    let mut trigger = serde_json::Map::new();
    trigger.insert("url-filter".into(), Value::String(url_filter));
    if rule.third_party_only && !rule.first_party_only {
        trigger.insert("load-type".into(), json!(["third-party"]));
    } else if rule.first_party_only && !rule.third_party_only {
        trigger.insert("load-type".into(), json!(["first-party"]));
    }
    if !rule.resource_types.is_empty() {
        trigger.insert("resource-type".into(), json!(rule.resource_types));
    }
    if !rule.if_domains.is_empty() {
        let wk: Vec<String> = rule.if_domains.iter().map(|d| format!("*{d}")).collect();
        trigger.insert("if-domain".into(), json!(wk));
    } else if !rule.unless_domains.is_empty() {
        let wk: Vec<String> = rule.unless_domains.iter().map(|d| format!("*{d}")).collect();
        trigger.insert("unless-domain".into(), json!(wk));
    }

    let action_type = match rule.exception {
        true => "ignore-previous-rules",
        false => "block",
    };
    Some(json!({
        "trigger": Value::Object(trigger),
        "action": { "type": action_type },
    }))
}

fn escape_webkit_regex(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    for ch in raw.chars() {
        match ch {
            '.' | '+' | '?' | '^' | '$' | '(' | ')' | '[' | ']' | '{' | '}' | '\\' | '*' => {
                out.push('\\');
                out.push(ch);
            }
            '|' => {}
            other => out.push(other),
        }
    }
    out
}

fn normalize_host_token(raw: &str) -> String {
    let s = raw
        .trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("*.")
        .trim_start_matches('*');
    let host = s.split(['/', '?', '#', ':']).next().unwrap_or("");
    host.trim_matches('.').to_ascii_lowercase()
}

fn is_valid_domain_token(dom: &str) -> bool {
    if dom.len() < 3 || dom.len() > 253 || !dom.contains('.') {
        return false;
    }
    dom.bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-')
        && !dom.starts_with('.')
        && !dom.ends_with('.')
        && !dom.contains("..")
}

fn is_safe_css_selector(sel: &str) -> bool {
    !sel.is_empty()
        && sel.len() <= 240
        && !sel.contains('{')
        && !sel.contains('}')
        && !sel.contains(';')
        && !sel.contains('\n')
        && !sel.contains('\r')
}

fn parse_domain_csv(raw: &str) -> (Vec<String>, Vec<String>) {
    let mut ifs = Vec::new();
    let mut unless = Vec::new();
    for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(neg) = item.strip_prefix('~') {
            let d = normalize_host_token(neg);
            if is_valid_domain_token(&d) {
                push_unique(&mut unless, &d);
            }
        } else {
            let d = normalize_host_token(item);
            if is_valid_domain_token(&d) {
                push_unique(&mut ifs, &d);
            }
        }
    }
    (ifs, unless)
}

fn parse_pipe_domains(raw: &str) -> (Vec<String>, Vec<String>) {
    let mut ifs = Vec::new();
    let mut unless = Vec::new();
    for item in raw.split('|').map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(neg) = item.strip_prefix('~') {
            let d = normalize_host_token(neg);
            if is_valid_domain_token(&d) {
                push_unique(&mut unless, &d);
            }
        } else {
            let d = normalize_host_token(item);
            if is_valid_domain_token(&d) {
                push_unique(&mut ifs, &d);
            }
        }
    }
    (ifs, unless)
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|existing| existing == item) {
        list.push(item.to_string());
    }
}

fn split_url_host_and_path(url: &str) -> Option<(String, &str)> {
    let rest = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or("").to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    Some((host, path))
}

fn domain_matches(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn matches_any_domain_suffix(host: &str, set: &HashSet<String>) -> bool {
    if set.contains(host) {
        return true;
    }
    let bytes = host.as_bytes();
    for (idx, &b) in bytes.iter().enumerate() {
        if b == b'.' && idx + 1 < bytes.len() && set.contains(&host[idx + 1..]) {
            return true;
        }
    }
    false
}

fn same_site_approx(a: &str, b: &str) -> bool {
    registrable_tail(a) == registrable_tail(b)
}

fn registrable_tail(host: &str) -> &str {
    let mut dots = 0usize;
    for (idx, b) in host.as_bytes().iter().enumerate().rev() {
        if *b == b'.' {
            dots += 1;
            if dots == 2 {
                return &host[idx + 1..];
            }
        }
    }
    host
}

fn network_rule_matches(
    rule: &NetworkRule,
    req_host: &str,
    req_path: &str,
    src_host: &str,
    is_third_party: bool,
    resource_type: &str,
) -> bool {
    if !domain_matches(req_host, &rule.domain) {
        return false;
    }
    if !rule.path_prefix.is_empty() && !req_path.starts_with(&rule.path_prefix) {
        return false;
    }
    if rule.third_party_only && !is_third_party {
        return false;
    }
    if rule.first_party_only && is_third_party {
        return false;
    }
    if !rule.resource_types.is_empty() && !resource_type.is_empty() {
        let rt = resource_type.to_ascii_lowercase();
        if !rule.resource_types.iter().any(|t| t == &rt) {
            return false;
        }
    }
    if !rule.if_domains.is_empty()
        && !rule
            .if_domains
            .iter()
            .any(|d| !src_host.is_empty() && domain_matches(src_host, d))
    {
        return false;
    }
    if !rule.unless_domains.is_empty()
        && rule
            .unless_domains
            .iter()
            .any(|d| !src_host.is_empty() && domain_matches(src_host, d))
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adblock_engine_blocks_youtube_ads_while_preserving_video_streams() {
        let set = AdblockRuleSet::with_builtins(AdblockLevel::Standard);
        let engine = AdblockEngine::from_ruleset(&set, &[]);

        // Must block YouTube ad endpoints & ad brokers
        assert!(engine
            .check_network_request(
                "https://www.youtube.com/pagead/adview?ai=123",
                "www.youtube.com",
                "raw"
            )
            .is_blocked());
        assert!(engine
            .check_network_request(
                "https://www.youtube.com/api/stats/ads?ns=yt",
                "www.youtube.com",
                "raw"
            )
            .is_blocked());
        assert!(engine
            .check_network_request(
                "https://googleads.g.doubleclick.net/pagead/id",
                "www.youtube.com",
                "raw"
            )
            .is_blocked());
        assert!(engine
            .check_network_request(
                "https://www.youtube.com/youtubei/v1/player/ad_break?key=abc",
                "www.youtube.com",
                "raw"
            )
            .is_blocked());

        // Must NEVER block YouTube core video streams or main player API
        assert!(!engine
            .check_network_request(
                "https://rr1---sn-abc.googlevideo.com/videoplayback?id=1",
                "www.youtube.com",
                "media"
            )
            .is_blocked());
        assert!(!engine
            .check_network_request(
                "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
                "www.youtube.com",
                "raw"
            )
            .is_blocked());
        assert!(!engine
            .check_network_request(
                "https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg",
                "www.youtube.com",
                "image"
            )
            .is_blocked());
    }

    #[test]
    fn adblock_parser_handles_abp_hosts_exceptions_cosmetics_and_scriptlets() {
        let mut set = AdblockRuleSet::new();
        let added = set.parse_list(
            r#"
! Comment line
0.0.0.0 badtracker.example
||ads.news.test/banner*$third-party,image
@@||good.badtracker.example^
news.test##.sponsored-card
youtube.com##+js(json-prune, adPlacements playerAds)
example.org##+js(set-constant, adsEnabled, false)
"#,
        );
        assert_eq!(added, 6);

        let engine = AdblockEngine::from_ruleset(&set, &["trusted.org".into()]);
        assert!(engine
            .check_network_request("https://badtracker.example/p.js", "news.test", "script")
            .is_blocked());
        assert!(!engine
            .check_network_request("https://good.badtracker.example/p.js", "news.test", "script")
            .is_blocked());
        assert!(!engine
            .check_network_request("https://badtracker.example/p.js", "trusted.org", "script")
            .is_blocked());

        let compiled =
            set.compile_webkit_content_blocker_json(&["trusted.org".into()], 2000, 0, 6);
        let arr: Vec<Value> =
            serde_json::from_str(&compiled.rules_json).expect("valid webkit json");
        // Exceptions (`ignore-previous-rules`) must appear AFTER block rules
        let last_block = arr
            .iter()
            .rposition(|v| v["action"]["type"] == "block")
            .expect("block rule");
        let first_exc = arr
            .iter()
            .position(|v| v["action"]["type"] == "ignore-previous-rules")
            .expect("exception rule");
        assert!(first_exc > last_block);
    }

    #[test]
    fn shield_script_prunes_youtube_ads_safely_without_inner_html() {
        let set = AdblockRuleSet::with_builtins(AdblockLevel::Standard);
        let js = set.compile_shield_script(true, &["allowed.example".into()]);
        assert!(js.contains("ytInitialPlayerResponse"));
        assert!(js.contains("adPlacements"));
        assert!(js.contains("playerAds"));
        assert!(js.contains("adSlots"));
        assert!(js.contains("enforcementMessageViewModel"));
        assert!(js.contains("Response.prototype.json"));
        assert!(js.contains("ad-showing"));
        assert!(js.contains("zenkoShield"));
        assert!(js.contains("allowed.example"));
        // Strict TrustedTypes/CSP safety: never use innerHTML
        assert!(!js.contains("innerHTML"));
    }

    #[test]
    fn webkit_compiled_builtin_rules_have_youtube_cosmetic_and_valid_json() {
        let set = AdblockRuleSet::with_builtins(AdblockLevel::Aggressive);
        let compiled = set.compile_webkit_content_blocker_json(&[], 20_000, 0, 0);
        let arr: Vec<Value> =
            serde_json::from_str(&compiled.rules_json).expect("valid webkit json");
        assert!(compiled.stats.network_rules >= 250);
        assert!(compiled.stats.cosmetic_rules >= 30);
        assert!(compiled.stats.scriptlet_rules >= 4);
        assert!(arr.iter().any(|r| {
            r["action"]["type"] == "css-display-none"
                && r["trigger"]["if-domain"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|d| d == "*youtube.com"))
                && r["action"]["selector"]
                    .as_str()
                    .is_some_and(|s| s.contains("ytd-ad-slot-renderer"))
        }));
    }
}
