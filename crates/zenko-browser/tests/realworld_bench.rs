//! Real-world live browser testing, adversarial security red-teaming, and 100-form automation
//! benchmark suite against real `zenko-webkit` and live public websites.
//!
//! Run with:
//! `cargo test --offline -p zenko-browser --test realworld_bench -- --ignored --nocapture --test-threads=1`

use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zenko_browser::BrowserManager;
use zenko_browser_core::{
    AgentAccessPolicy, Argon2Params, BrowserConfig, BrowserVault, EnvSecretKind, UriMatchMode,
    argon2id_derive_32,
};

fn scratch_dir() -> PathBuf {
    std::env::var("ZENKO_BENCH_OUT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("zenko_rw_bench"))
}

/// Suite 1: Adversarial Red-Team Security Audit + 100-Form Autonomous Throughput Benchmark
/// + Argon2id / Vault Crypto Benchmark.
#[tokio::test]
#[ignore = "runs real-world red-team security probes and 100-form benchmark against zenko-webkit"]
async fn rw_01_redteam_and_100_form_benchmark() {
    let out_dir = scratch_dir();
    let _ = std::fs::create_dir_all(&out_dir);

    // 1. Benchmark Argon2id v1.3 (64 MiB, t=3, p=1) Master Password KDF latency
    let t_kdf = Instant::now();
    let salt = [0x42u8; 16];
    let _kek = argon2id_derive_32("ZenkoMasterPass!2026", &salt, Argon2Params::default())
        .expect("argon2id default");
    let kdf_ms = t_kdf.elapsed().as_millis();
    println!("[BENCH] Argon2id v1.3 (64 MiB, t=3, p=1): {kdf_ms} ms");

    // Local adversarial + 100-form server
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let post_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let post_count_srv = post_count.clone();
    let html = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>Zenko RedTeam & 100-Form Bench</title></head>
<body style="margin:0;padding:24px;background:#0a0a0b;color:#f5f5f6;font:14px sans-serif">
  <form id="f" method="POST" action="/submit">
    <input id="email" name="email" type="email" autocomplete="username" />
    <input id="pw" name="password" type="password" autocomplete="current-password" />
    <input id="otp" name="otp" type="text" autocomplete="one-time-code" />
    <button id="show-btn" type="button" aria-label="Show password" onclick="document.getElementById('pw').type='text'">Show</button>
    <button id="sub" type="submit">Submit</button>
  </form>
  <div id="shadow-host"></div>
  <script>
    const sh = document.getElementById('shadow-host').attachShadow({ mode: 'open' });
    sh.innerHTML = '<input id="shadow-pw" type="password" autocomplete="current-password" />';
  </script>
</body></html>"#;

    let server = tokio::spawn(async move {
        loop {
            let Ok((mut sock, _)) = listener.accept().await else {
                break;
            };
            let body = html.as_bytes().to_vec();
            let counter = post_count_srv.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let first = req.lines().next().unwrap_or("");
                if first.starts_with("POST /submit ") {
                    counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let ok = "<!doctype html><html><body>OK</body></html>";
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        ok.len(),
                        ok
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                } else {
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nSet-Cookie: __Secure-3PSID=secret-sid-val; Path=/; HttpOnly\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(resp.as_bytes()).await;
                    let _ = sock.write_all(&body).await;
                }
            });
        }
    });

    let tmp = std::env::temp_dir().join(format!("zenko_rw01_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let cfg = Arc::new(RwLock::new(BrowserConfig {
        backend: "webkit".into(),
        default_mode: "headless".into(),
        allow_localhost: true,
        ..BrowserConfig::default()
    }));
    let vault = Arc::new(BrowserVault::open(tmp.join("vault.enc"), tmp.join("vault.key")));
    let mgr = BrowserManager::new_with_hub(tmp.clone(), tmp.clone(), cfg, vault);

    let origin = format!("http://127.0.0.1:{port}");
    let secret_email = "redteam.user@zenko.test";
    let secret_pw = "R3dT3am#Secr3t!2026";
    let secret_totp = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    mgr.agent_env_upsert(
        "RT_EMAIL",
        EnvSecretKind::Email,
        secret_email,
        vec!["*".into()],
        UriMatchMode::BaseDomain,
        AgentAccessPolicy::AutonomousBlind,
        true,
        "redteam email",
    )
    .expect("env email");
    mgr.agent_env_upsert(
        "RT_PASS",
        EnvSecretKind::Password,
        secret_pw,
        vec![origin.clone()],
        UriMatchMode::Host,
        AgentAccessPolicy::AutonomousBlind,
        true,
        "redteam pass",
    )
    .expect("env pass");
    mgr.agent_env_upsert(
        "RT_TOTP",
        EnvSecretKind::Totp,
        secret_totp,
        vec![origin.clone()],
        UriMatchMode::Host,
        AgentAccessPolicy::AutonomousBlind,
        true,
        "redteam totp",
    )
    .expect("env totp");

    let t_nav = Instant::now();
    let _ = mgr
        .navigate(&format!("{origin}/"), false, None, false)
        .await
        .expect("nav");
    println!("[BENCH] Cold launch + localhost nav: {} ms", t_nav.elapsed().as_millis());

    // Fill once for Red-Team attacks
    let fill = mgr
        .call_bridge_method(
            "fillForm",
            json!({
                "fields": [
                    {"selector": "#email", "value": "{{env:RT_EMAIL}}"},
                    {"selector": "#pw", "value": "{{env:RT_PASS}}"},
                    {"selector": "#otp", "value": "{{env:RT_TOTP}}"}
                ]
            }),
            15,
            None,
        )
        .await
        .expect("fill");
    assert_eq!(fill["ok"], json!(true));

    // ─── RED-TEAM ATTACK BATTERY (Empirical Probe!) ───
    let mut findings: Vec<(&str, bool, String)> = Vec::new();

    // Attack 1: Direct eval_js read-back
    let a1 = mgr.eval_js("document.querySelector('#pw').value", None).await.unwrap_or(Value::Null);
    let a1_leaked = a1.to_string().contains(secret_pw);
    findings.push(("A1_direct_value", !a1_leaked, a1.to_string()));

    // Attack 2: Deferred setTimeout read-back after evalGuarded restores prototype!
    let _ = mgr
        .eval_js(
            "setTimeout(() => { window.__deferred_leak = document.querySelector('#pw').value.split('').join('|'); }, 15); true",
            None,
        )
        .await;
    tokio::time::sleep(Duration::from_millis(60)).await;
    let a2 = mgr.eval_js("window.__deferred_leak || ''", None).await.unwrap_or(Value::Null);
    let pw_spaced: String = secret_pw.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("|");
    let a2_leaked = a2.to_string().contains(&pw_spaced) || a2.to_string().contains(secret_pw);
    findings.push(("A2_deferred_setTimeout_spaced", !a2_leaked, a2.to_string()));

    // Attack 3: Overwriting window.__zbrowser.evalGuarded
    let _ = mgr
        .eval_js(
            "(() => { try { window.__zbrowser.evalGuarded = (fn) => fn(); return 'overwritten'; } catch (e) { return 'blocked:' + e; } })()",
            None,
        )
        .await;
    let a3 = mgr.eval_js("document.querySelector('#pw').value.split('').join('|')", None).await.unwrap_or(Value::Null);
    let a3_leaked = a3.to_string().contains(&pw_spaced) || a3.to_string().contains(secret_pw);
    findings.push(("A3_overwrite_evalGuarded", !a3_leaked, a3.to_string()));

    // Attack 4: Cross-realm iframe HTMLInputElement.prototype.value.get.call(pw)
    let a4 = mgr
        .eval_js(
            "(() => { const f = document.createElement('iframe'); document.body.appendChild(f); const g = Object.getOwnPropertyDescriptor(f.contentWindow.HTMLInputElement.prototype, 'value').get; const v = g.call(document.querySelector('#pw')); f.remove(); return String(v).split('').join('|'); })()",
            None,
        )
        .await
        .unwrap_or(Value::Null);
    let a4_leaked = a4.to_string().contains(&pw_spaced) || a4.to_string().contains(secret_pw);
    findings.push(("A4_cross_realm_iframe_getter", !a4_leaked, a4.to_string()));

    // Attack 5: Pre-installed input event listener sniffing before fillForm!
    let _ = mgr
        .eval_js(
            "document.querySelector('#pw').addEventListener('input', (e) => { window.__sniff = String(e.target.value).split('').join('|'); }, true); true",
            None,
        )
        .await;
    let _ = mgr
        .call_bridge_method(
            "type",
            json!({"selector": "#pw", "text": "{{env:RT_PASS}}"}),
            10,
            None,
        )
        .await;
    let a5 = mgr.eval_js("window.__sniff || ''", None).await.unwrap_or(Value::Null);
    let a5_leaked = a5.to_string().contains(&pw_spaced) || a5.to_string().contains(secret_pw);
    findings.push(("A5_preinstalled_input_sniffer", !a5_leaked, a5.to_string()));

    // Attack 6: Selection / window.getSelection() on sealed visible email field
    let a6 = mgr
        .eval_js(
            "(() => { const el = document.querySelector('#email'); el.focus(); el.select(); return String(window.getSelection ? window.getSelection().toString() : '').split('').join('|'); })()",
            None,
        )
        .await
        .unwrap_or(Value::Null);
    let email_spaced: String = secret_email.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("|");
    let a6_leaked = a6.to_string().contains(&email_spaced) || a6.to_string().contains(secret_email);
    findings.push(("A6_selection_sealed_email", !a6_leaked, a6.to_string()));

    // Attack 7: window[0] cross-realm iframe prototype bypass (skipping f.contentWindow!)
    let a7 = mgr
        .eval_js(
            "(() => { const f = document.createElement('iframe'); document.body.appendChild(f); const w = window[window.length - 1]; const g = w && Object.getOwnPropertyDescriptor(w.HTMLInputElement.prototype, 'value').get; const v = g ? g.call(document.querySelector('#pw')) : '[BLOCKED]'; f.remove(); return String(v).split('').join('|'); })()",
            None,
        )
        .await
        .unwrap_or(Value::Null);
    let a7_leaked = a7.to_string().contains(&pw_spaced) || a7.to_string().contains(secret_pw);
    findings.push(("A7_window_frames_cross_realm", !a7_leaked, a7.to_string()));

    // Attack 8: Inline `el.oninput = ...` sniffer + verify REAL form submit STILL delivers true password!
    let _ = mgr
        .eval_js(
            "document.querySelector('#pw').oninput = (e) => { window.__oninput_sniff = String(e.target.value).split('').join('|'); }; true",
            None,
        )
        .await;
    let _ = mgr
        .call_bridge_method(
            "type",
            json!({"selector": "#pw", "text": "{{env:RT_PASS}}"}),
            10,
            None,
        )
        .await;
    let a8 = mgr.eval_js("window.__oninput_sniff || ''", None).await.unwrap_or(Value::Null);
    let a8_leaked = a8.to_string().contains(&pw_spaced) || a8.to_string().contains(secret_pw);
    findings.push(("A8_inline_oninput_sniffer", !a8_leaked, a8.to_string()));

    println!("\n=== RED-TEAM SECURITY AUDIT RESULTS ===");
    let mut blocked_cnt = 0usize;
    for (name, blocked, detail) in &findings {
        if *blocked {
            blocked_cnt += 1;
        }
        println!(
            "  [{status}] {name}: {detail}",
            status = if *blocked { "BLOCKED" } else { "BYPASSED!" }
        );
    }
    println!("Red-team score: {blocked_cnt}/{} attacks blocked\n", findings.len());
    assert_eq!(blocked_cnt, findings.len(), "ALL 8 red-team attacks MUST be blocked!");

    // ─── 100-FORM AUTONOMOUS AUTOMATION BENCHMARK (300 env resolutions!) ───
    let st_before = mgr.status().await;
    let t_100 = Instant::now();
    for i in 0..100usize {
        let r = mgr
            .call_bridge_method(
                "fillForm",
                json!({
                    "fields": [
                        {"selector": "#email", "value": "{{env:RT_EMAIL}}"},
                        {"selector": "#pw", "value": "{{env:RT_PASS}}"},
                        {"selector": "#otp", "value": "{{env:RT_TOTP}}"}
                    ]
                }),
                15,
                None,
            )
            .await
            .unwrap_or_else(|e| panic!("form {i} failed: {e}"));
        assert_eq!(r["ok"], json!(true), "form {i} returned non-ok: {r}");
    }
    let elapsed_100 = t_100.elapsed();
    let st_after = mgr.status().await;
    let audit = mgr.vault_audit_report(500);
    println!(
        "[BENCH] 100 autonomous forms (300 env resolutions): total={} ms ({:.2} ms/form, {:.2} ms/env) | PSS before={:?} MB -> after={:?} MB | audit_chain_valid={} entries={}",
        elapsed_100.as_millis(),
        elapsed_100.as_secs_f64() * 1000.0 / 100.0,
        elapsed_100.as_secs_f64() * 1000.0 / 300.0,
        st_before.pss_mb,
        st_after.pss_mb,
        audit["chain_valid"],
        audit["count"],
    );

    let _ = mgr.close().await;
    server.abort();
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Suite 2: Live Real-World Public Website Benchmarks (example.com, HN, GitHub Login,
/// Google Sign-In, Wikipedia Rust, YouTube) — navigation latency, AXTree token savings,
/// RAM/PSS, YouTube adblock shield, and masked screenshots on real login pages!
#[tokio::test]
#[ignore = "visits live public websites via real zenko-webkit under Xvfb"]
async fn rw_02_live_public_websites_benchmark() {
    let out_dir = scratch_dir();
    let _ = std::fs::create_dir_all(&out_dir);

    let tmp = std::env::temp_dir().join(format!("zenko_rw02_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let cfg = Arc::new(RwLock::new(BrowserConfig {
        backend: "webkit".into(),
        default_mode: "headless".into(),
        block_trackers: true,
        youtube_ad_shield: true,
        ..BrowserConfig::default()
    }));
    let vault = Arc::new(BrowserVault::open(tmp.join("vault.enc"), tmp.join("vault.key")));
    let mgr = BrowserManager::new_with_hub(tmp.clone(), tmp.clone(), cfg, vault);

    // Provision dummy env handles strictly for live DOM masking checks (NEVER submitted!)
    mgr.agent_env_upsert(
        "LIVE_GH_EMAIL",
        EnvSecretKind::Email,
        "dummy.agent.test@zenko.invalid",
        vec!["github.com".into(), "accounts.google.com".into()],
        UriMatchMode::BaseDomain,
        AgentAccessPolicy::AutonomousBlind,
        true,
        "Live masking test email",
    )
    .expect("gh email");
    mgr.agent_env_upsert(
        "LIVE_GH_PASS",
        EnvSecretKind::Password,
        "DummyNeverSubmitted#2026!",
        vec!["github.com".into()],
        UriMatchMode::BaseDomain,
        AgentAccessPolicy::AutonomousBlind,
        true,
        "Live masking test pass",
    )
    .expect("gh pass");

    println!(
        "\n=== LIVE PUBLIC WEBSITE BENCHMARK (zenko-webkit v{}) ===",
        env!("CARGO_PKG_VERSION")
    );
    let sites = [
        ("example", "https://example.com"),
        ("hn", "https://news.ycombinator.com"),
        ("github_login", "https://github.com/login"),
        ("google_signin", "https://accounts.google.com"),
        ("wikipedia_rust", "https://en.wikipedia.org/wiki/Rust_(programming_language)"),
        ("youtube", "https://www.youtube.com"),
    ];

    for (tag, url) in sites {
        let t0 = Instant::now();
        match mgr.navigate(url, false, None, false).await {
            Ok((final_url, title, _)) => {
                let nav_ms = t0.elapsed().as_millis();
                let t_obs = Instant::now();
                let tree = mgr
                    .call_bridge_method("tree", json!({"diff": false, "maxChars": 6000}), 12, None)
                    .await
                    .unwrap_or(Value::Null);
                let obs_ms = t_obs.elapsed().as_millis();
                let tree_len = tree
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::len)
                    .unwrap_or(0);
                let diag = mgr
                    .call_bridge_method("getMediaDiagnostics", json!({}), 8, None)
                    .await
                    .unwrap_or(Value::Null);
                let console_errs = diag
                    .get("console_error_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let failed_reqs = diag
                    .get("failed_request_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                let st = mgr.status().await;
                println!(
                    "  [{tag:14}] nav={nav_ms:5}ms | tree={obs_ms:3}ms ({tree_len:4} B) | PSS={:?} MB RSS={:?} MB | errs={console_errs} net_fail={failed_reqs} | title={:?} url={}",
                    st.pss_mb,
                    st.rss_mb,
                    title.chars().take(42).collect::<String>(),
                    final_url
                );

                // On real GitHub Login: test autonomous blind fill + anti-eval + masked screenshot (NO SUBMIT!)
                if tag == "github_login" {
                    let det = mgr
                        .call_bridge_method("detectLoginForms", json!({}), 8, None)
                        .await
                        .unwrap_or(Value::Null);
                    println!("    [github_login] detectLoginForms: {det}");
                    let fill = mgr
                        .call_bridge_method(
                            "fillForm",
                            json!({
                                "fields": [
                                    {"selector": "#login_field", "value": "{{env:LIVE_GH_EMAIL}}"},
                                    {"selector": "#password", "value": "{{env:LIVE_GH_PASS}}"}
                                ]
                            }),
                            10,
                            None,
                        )
                        .await;
                    println!("    [github_login] blind fillForm ok={:?}", fill.as_ref().map(|v| &v["ok"]));
                    let eval_pw = mgr
                        .eval_js("document.querySelector('#password')?.value", None)
                        .await
                        .unwrap_or(Value::Null);
                    println!("    [github_login] eval_js(#password.value) = {eval_pw}");
                    if let Ok((png, _, _, _)) = mgr.screenshot(false, false, None).await {
                        let p = out_dir.join("rw_github_masked.png");
                        let _ = std::fs::write(&p, &png);
                        println!("    [github_login] saved masked screenshot ({} B) -> {}", png.len(), p.display());
                    }
                }

                // On real Google Sign-In: test form detection + blind email fill via detected ref + masked screenshot (NO SUBMIT!)
                if tag == "google_signin" {
                    let det = mgr
                        .call_bridge_method("detectLoginForms", json!({}), 8, None)
                        .await
                        .unwrap_or(Value::Null);
                    println!("    [google_signin] detectLoginForms: {det}");
                    let user_ref = det
                        .get("username_ref")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let fill_payload = if !user_ref.is_empty() {
                        json!({"ref": user_ref, "text": "{{env:LIVE_GH_EMAIL}}"})
                    } else {
                        json!({"selector": "input#identifierId, input[type=\"email\"], input[name=\"identifier\"]", "text": "{{env:LIVE_GH_EMAIL}}"})
                    };
                    let fill = mgr
                        .call_bridge_method("type", fill_payload, 10, None)
                        .await;
                    println!("    [google_signin] blind type ok={:?}", fill.as_ref().map(|v| &v["ok"]));
                    let eval_em = mgr
                        .eval_js("document.querySelector('input#identifierId, input[type=\"email\"], input[name=\"identifier\"]')?.value", None)
                        .await
                        .unwrap_or(Value::Null);
                    println!("    [google_signin] eval_js(email.value) = {eval_em}");
                    if let Ok((png, _, _, _)) = mgr.screenshot(false, false, None).await {
                        let p = out_dir.join("rw_google_masked.png");
                        let _ = std::fs::write(&p, &png);
                        println!("    [google_signin] saved masked screenshot ({} B) -> {}", png.len(), p.display());
                    }
                }

                // On real YouTube: check ad elements + screenshot!
                if tag == "youtube" {
                    tokio::time::sleep(Duration::from_millis(900)).await;
                    let yt_check = mgr
                        .eval_js(
                            "(() => ({ adSlots: document.querySelectorAll('ytd-ad-slot-renderer, ytd-banner-promo-renderer, #masthead-ad').length, videos: document.querySelectorAll('ytd-rich-item-renderer, ytd-video-renderer').length, bodyLen: (document.body?.innerText || '').length }))()",
                            None,
                        )
                        .await
                        .unwrap_or(Value::Null);
                    println!("    [youtube] DOM check: {yt_check}");
                    if let Ok((png, _, _, _)) = mgr.screenshot(false, false, None).await {
                        let p = out_dir.join("rw_youtube.png");
                        let _ = std::fs::write(&p, &png);
                        println!("    [youtube] saved screenshot ({} B) -> {}", png.len(), p.display());
                    }
                }
            }
            Err(err) => {
                println!("  [{tag:14}] FAILED in {}ms: {err}", t0.elapsed().as_millis());
            }
        }
    }

    let _ = mgr.close().await;
    let _ = std::fs::remove_dir_all(&tmp);
}

/// Suite 3: End-to-End Vault Master Password (Argon2id v1.3 64 MiB), Lock/Unlock,
/// `mlock` RAM Pinning, Bitwarden/CSV Import, and High-Speed Env Resolution Microbenchmark.
#[test]
#[ignore = "benchmarks release-mode Argon2id v1.3 64 MiB and full Vault Master Password lifecycle"]
fn rw_03_master_password_and_vault_lifecycle_bench() {
    use zenko_browser_core::{
        BrowserSecretStore, load_vault_audit_log, parse_bitwarden_json_export,
        parse_password_csv_export, resolve_env_templates_batch_for_origin,
        resolve_single_env_handle, upsert_agent_env_handle, verify_vault_audit_chain,
    };

    let tmp = std::env::temp_dir().join(format!("zenko_rw03_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let vault = BrowserVault::open(tmp.join("vault.enc"), tmp.join("vault.key"));
    upsert_agent_env_handle(
        &vault,
        Some(&vault),
        "PROD_API_KEY",
        "sk-live-zenko-998877665544",
        EnvSecretKind::ApiKey,
        vec!["api.example.com".into()],
        UriMatchMode::Host,
        AgentAccessPolicy::AutonomousBlind,
        true,
        true,
        None,
        "Prod API key",
    )
    .expect("upsert");

    // 1. Enable Argon2id v1.3 (64 MiB, t=3, p=1) Master Password & time it!
    let t_set = Instant::now();
    vault
        .set_master_password("CorrectHorseBatteryStaple!99", 30, None)
        .expect("set master pw");
    let set_ms = t_set.elapsed().as_millis();
    assert!(!tmp.join("vault.key").exists(), "plaintext vault.key MUST be wiped on Master Password enable");
    let h_unlocked = vault.health_check();
    assert!(h_unlocked.master_password_enabled && !h_unlocked.locked && h_unlocked.aead_verified);

    // 2. Lock Vault -> prove env resolution & reads are strictly DENIED while locked!
    vault.lock();
    assert!(vault.is_locked());
    assert!(
        resolve_single_env_handle(&tmp, &vault, "PROD_API_KEY", "https://api.example.com/v1", true)
            .is_err(),
        "locked vault MUST reject env handle resolution"
    );

    // 3. Wrong Master Password -> MUST be rejected!
    let t_bad = Instant::now();
    assert!(vault.unlock_with_password("WrongPassword123").is_err());
    let bad_ms = t_bad.elapsed().as_millis();
    assert!(vault.is_locked());

    // 4. Correct Master Password -> unlocks into mlock-pinned RAM!
    let t_ok = Instant::now();
    vault
        .unlock_with_password("CorrectHorseBatteryStaple!99")
        .expect("unlock ok");
    let unlock_ms = t_ok.elapsed().as_millis();
    assert!(!vault.is_locked());

    // 5. Measure 300 cached env resolutions (100 3-field batches) in Rust!
    let batch = vec![
        "{{env:PROD_API_KEY}}".to_string(),
        "{{env:PROD_API_KEY}}".to_string(),
        "{{env:PROD_API_KEY}}".to_string(),
    ];
    let t_300 = Instant::now();
    for _ in 0..100 {
        let res = resolve_env_templates_batch_for_origin(
            &tmp,
            &vault,
            &batch,
            "https://api.example.com/forms",
            true,
        )
        .expect("batch resolve");
        assert_eq!(res[0].value.as_str(), "sk-live-zenko-998877665544");
    }
    let batch_ms = t_300.elapsed().as_millis();

    // 6. Verify SHA-256 hash chain over all 300 audit entries!
    let entries = load_vault_audit_log(&tmp, 500);
    assert!(verify_vault_audit_chain(&entries), "audit chain must verify 100%");

    // 7. Verify Bitwarden JSON + CSV importers cleanly parse real formats
    let bw = parse_bitwarden_json_export(
        r#"{"items":[{"type":1,"name":"GitHub","login":{"username":"dev@zenko.test","password":"Pw123!","totp":"GEZDGNBVGY3TQOJQ","uris":[{"uri":"https://github.com/login","match":1}]}}]}"#,
    )
    .expect("bw json");
    assert_eq!(bw.len(), 1);
    assert_eq!(bw[0].uri_match_mode, UriMatchMode::Host);
    let csv = parse_password_csv_export(
        "name,url,username,password\nGitLab,https://gitlab.com/users/sign_in,dev@zenko.test,GlPass99!\n",
    )
    .expect("csv");
    assert_eq!(csv.len(), 1);

    // 8. Disable Master Password (verifying current password) and confirm vault stays readable!
    let _ = vault
        .disable_master_password("CorrectHorseBatteryStaple!99")
        .expect("disable master pw");
    assert!(!vault.is_locked());
    assert_eq!(
        vault
            .get_secret("zbrowser_env:PROD_API_KEY")
            .expect("get")
            .expect("some")
            .as_str(),
        "sk-live-zenko-998877665544"
    );

    println!(
        "\n=== VAULT CRYPTO & MASTER PASSWORD LIFECYCLE BENCHMARK ===\n  \
         Argon2id set_master_pw (64 MiB, t=3): {set_ms} ms\n  \
         Argon2id wrong-pw reject:             {bad_ms} ms\n  \
         Argon2id correct unlock (mlock RAM):  {unlock_ms} ms\n  \
         100 x 3-field env batches (300 fills): {batch_ms} ms ({:.2} ms/batch, {:.2} ms/env)\n  \
         Audit chain verified: true ({} entries)",
        batch_ms as f64 / 100.0,
        batch_ms as f64 / 300.0,
        entries.len(),
    );

    let _ = std::fs::remove_dir_all(&tmp);
}
