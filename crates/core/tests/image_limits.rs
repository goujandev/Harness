//! How large can an image be before the API rejects it or stops reading small text?
//! cargo test -p harness-core --test image_limits -- --ignored --nocapture
use base64::Engine;
use serde_json::{Value, json};

/// A wide white image with small "7291" digits (each block `px` pixels) near the bottom right.
fn png(w: u32, h: u32, px: u32) -> String {
    let font = [["11111","00001","00010","00100","01000","01000","01000"],["01110","10001","00001","00110","01000","10000","11111"],["01110","10001","10001","01111","00001","00001","01110"],["00100","01100","00100","00100","00100","00100","01110"]];
    let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([255; 3]));
    let (x0, y0) = (w - px * 26, h - px * 10);
    for (n, g) in font.iter().enumerate() { for (y, r) in g.iter().enumerate() { for (x, b) in r.bytes().enumerate() { if b == b'1' {
        for a in 0..px { for c in 0..px { img.put_pixel(x0 + (n as u32 * 6 + x as u32) * px + a, y0 + y as u32 * px + c, image::Rgb([0; 3])); } }
    } } } }
    let mut o = std::io::Cursor::new(Vec::new());
    img.write_to(&mut o, image::ImageFormat::Png).unwrap();
    base64::engine::general_purpose::STANDARD.encode(o.into_inner())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "uses the live API"]
async fn sizes() {
    let key = harness_core::secrets::get("near-api-key").unwrap();
    let http = reqwest::Client::new();
    let rows = futures_util::future::join_all([(1000, 1000), (1920, 1080), (2560, 1440), (3840, 2160), (4096, 4096), (1200, 4000), (1200, 8000), (8000, 1200)].map(|(w, h)| {
        let (http, key) = (http.clone(), key.clone());
        async move {
            let body = json!({"model": "deepseek-ai/DeepSeek-V4.1-Flash-1214-abliterated", "reasoning_effort": "none", "max_tokens": 60, "messages": [{"role": "user", "content": [
                {"type": "text", "text": "One small number is printed near the bottom right. Reply with only that number."},
                {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{}", png(w, h, 2))}}]}]});
            let r = http.post("https://cloud-api.near.ai/v1/chat/completions").bearer_auth(key).json(&body).timeout(std::time::Duration::from_secs(50)).send().await;
            match r { Ok(r) => { let s = r.status(); let v: Value = r.json().await.unwrap_or_default();
                format!("{w}x{h}: {s} tokens={} answer={} {}", v["usage"]["prompt_tokens"], v["choices"][0]["message"]["content"], v["error"]["message"].as_str().unwrap_or("")) }, Err(e) => format!("{w}x{h}: {}", e.without_url()) }
        }
    })).await;
    println!("{}", rows.join("\n"));
}
