//! The providers against a simulated server on this computer: what goes out,
//! what comes back, and how failures are named. Answers follow the formats
//! the distributors document (Mouser Swagger V1, Digi-Key Product
//! Information v4, TME openapi.json); a real distributor was not asked.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tronic_prices::*;

#[derive(Clone, Debug)]
struct Request {
    line: String,
    head: String,
    body: String,
}

struct Server {
    url: String,
    seen: Arc<Mutex<Vec<Request>>>,
}

/// Answers by the start of the path; `None` as status means: never answer.
fn serve(routes: Vec<(&'static str, Option<u16>, String)>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            let _ = reader.read_line(&mut line);
            let mut head = String::new();
            let mut length = 0usize;
            loop {
                let mut header = String::new();
                if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                    break;
                }
                if let Some(value) = header.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap_or(0);
                }
                head.push_str(&header);
            }
            let mut body = vec![0u8; length];
            let _ = reader.read_exact(&mut body);
            let path = line
                .split_whitespace()
                .nth(1)
                .unwrap_or_default()
                .to_owned();
            log.lock().unwrap().push(Request {
                line: line.clone(),
                head,
                body: String::from_utf8_lossy(&body).into_owned(),
            });
            let Some((_, status, answer)) = routes
                .iter()
                .find(|(prefix, _, _)| path.starts_with(prefix))
            else {
                let _ = stream.write_all(
                    b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                );
                continue;
            };
            let Some(status) = status else {
                // Holds the connection without answering.
                std::thread::sleep(Duration::from_secs(5));
                continue;
            };
            let reply = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}",
                answer.len()
            );
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Server { url, seen }
}

fn parts(numbers: &[&str]) -> Vec<PartQuery> {
    numbers
        .iter()
        .map(|n| PartQuery {
            part_number: (*n).to_owned(),
            quantity: 10,
        })
        .collect()
}

fn offers(answers: &Answers, part: &str) -> Vec<Offer> {
    match answers.get(part) {
        Some(Lookup::Found(offers)) => offers.clone(),
        other => panic!("{part}: {other:?}"),
    }
}

const MOUSER_ANSWER: &str = r#"{"Errors": [], "SearchResults": {"NumberOfResult": 1, "Parts": [{
  "ManufacturerPartNumber": "NE555P", "Manufacturer": "Texas Instruments", "MouserPartNumber": "595-NE555P",
  "Availability": "12345 In Stock", "AvailabilityInStock": "12345", "LeadTime": "6 Weeks", "Min": "1", "Mult": "1",
  "ProductDetailUrl": "https://www.mouser.de/ProductDetail/595-NE555P",
  "PriceBreaks": [{"Quantity": 1, "Price": "0,50 €", "Currency": "EUR"}, {"Quantity": 10, "Price": "0,40 €", "RawPrice": 0.4, "Currency": "EUR"}]
}]}}"#;

#[test]
fn mouser_sends_only_part_numbers_and_reads_prices_and_stock() {
    let server = serve(vec![(
        "/api/v1/search/partnumber",
        Some(200),
        MOUSER_ANSWER.to_owned(),
    )]);
    let provider = MouserProvider::new(MouserConfig {
        base_url: server.url.clone(),
        key: "KEY-1".into(),
    })
    .unwrap();
    let answers = provider.query(&parts(&["NE555P", "XYZ-UNKNOWN"])).unwrap();
    let ne555 = offers(&answers, "NE555P");
    assert_eq!(ne555[0].stock, Some(12345));
    assert_eq!(ne555[0].currency, "EUR");
    assert_eq!(ne555[0].breaks.len(), 2);
    assert!((ne555[0].breaks[0].unit_price - 0.5).abs() < 1e-9);
    assert_eq!(answers.get("XYZ-UNKNOWN"), Some(&Lookup::NotFound));
    let seen = server.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert!(seen[0].line.contains("apiKey=KEY-1"));
    let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"SearchByPartRequest": {"mouserPartNumber": "NE555P|XYZ-UNKNOWN", "partSearchOptions": "Exact"}})
    );
}

#[test]
fn mouser_asks_ten_at_a_time() {
    let server = serve(vec![(
        "/api/v1/search/partnumber",
        Some(200),
        MOUSER_ANSWER.to_owned(),
    )]);
    let provider = MouserProvider::new(MouserConfig {
        base_url: server.url.clone(),
        key: "K".into(),
    })
    .unwrap();
    let numbers: Vec<String> = (0..23).map(|i| format!("P{i}")).collect();
    let refs: Vec<&str> = numbers.iter().map(String::as_str).collect();
    provider.query(&parts(&refs)).unwrap();
    assert_eq!(server.seen.lock().unwrap().len(), 3);
}

#[test]
fn digikey_takes_a_token_and_reads_each_variation() {
    let details = r#"{"SearchLocaleUsed": {"Site": "DE", "Language": "en", "Currency": "EUR"},
      "Product": {"ManufacturerProductNumber": "NE555P", "Manufacturer": {"Name": "Texas Instruments"},
        "QuantityAvailable": 5000, "ManufacturerLeadWeeks": "6", "ProductUrl": "https://www.digikey.de/x",
        "ProductVariations": [
          {"DigiKeyProductNumber": "296-1411-5-ND", "StandardPricing": [{"BreakQuantity": 1, "UnitPrice": 0.45, "TotalPrice": 0.45}], "MinimumOrderQuantity": 1, "QuantityAvailableforPackageType": 4000},
          {"DigiKeyProductNumber": "296-1411-1-ND", "StandardPricing": [{"BreakQuantity": 2500, "UnitPrice": 0.12}], "MinimumOrderQuantity": 2500}
        ]}}"#;
    let server = serve(vec![
        (
            "/v1/oauth2/token",
            Some(200),
            r#"{"access_token": "TOKEN-9", "expires_in": 600, "token_type": "Bearer"}"#.to_owned(),
        ),
        (
            "/products/v4/search/NE555P/productdetails",
            Some(200),
            details.to_owned(),
        ),
    ]);
    let provider = DigiKeyProvider::new(DigiKeyConfig {
        base_url: server.url.clone(),
        client_id: "CID".into(),
        client_secret: "SECRET".into(),
        account_id: "12345".into(),
        site: "DE".into(),
        currency: "EUR".into(),
    })
    .unwrap();
    let answers = provider.query(&parts(&["NE555P", "NOPE 1"])).unwrap();
    let ne555 = offers(&answers, "NE555P");
    assert_eq!(ne555.len(), 2);
    assert_eq!(ne555[0].sku.as_deref(), Some("296-1411-5-ND"));
    assert_eq!(ne555[0].stock, Some(4000));
    assert_eq!(ne555[1].minimum, Some(2500));
    assert_eq!(ne555[0].lead_time.as_deref(), Some("6 weeks"));
    assert_eq!(answers.get("NOPE 1"), Some(&Lookup::NotFound));
    let seen = server.seen.lock().unwrap();
    assert!(seen[0].line.starts_with("POST /v1/oauth2/token"));
    assert!(
        seen[0].body.contains("grant_type=client_credentials")
            && seen[0].body.contains("client_id=CID")
    );
    let detail = &seen[1];
    let head = detail.head.to_ascii_lowercase();
    assert!(head.contains("authorization: bearer token-9"));
    assert!(
        head.contains("x-digikey-client-id: cid") && head.contains("x-digikey-account-id: 12345")
    );
    // A blank in a part number is encoded, not cut off.
    assert!(
        seen[2]
            .line
            .contains("/products/v4/search/NOPE%201/productdetails"),
        "{}",
        seen[2].line
    );
    // The token is asked once.
    assert_eq!(seen.iter().filter(|r| r.line.contains("oauth2")).count(), 1);
}

#[test]
fn tme_maps_part_numbers_to_symbols_then_asks_prices_and_stock() {
    let products = r#"{"status": "OK", "data": {"elements": [
      {"symbol": "NE555P-TI", "manufacturer_symbols": ["NE555P"], "manufacturer": {"id": 1, "name": "TEXAS INSTRUMENTS"}, "minimal_amount": 1, "multiples": 1}
    ]}}"#;
    let data = r#"{"status": "OK", "data": {"elements": [
      {"symbol": "NE555P-TI", "stock_quantity": 2500, "prices": {"currency": "EUR", "type": "NET", "elements": [{"amount": 1, "price": 0.39, "special": false}, {"amount": 25, "price": 0.29}]}}
    ]}}"#;
    let server = serve(vec![
        (
            "/auth/token",
            Some(200),
            r#"{"access_token": "T", "token_type": "Bearer", "expires_in": 300}"#.to_owned(),
        ),
        ("/products/data", Some(200), data.to_owned()),
        ("/products", Some(200), products.to_owned()),
    ]);
    let provider = TmeProvider::new(TmeConfig {
        base_url: server.url.clone(),
        token: "tok".into(),
        secret: "sec".into(),
        country: "DE".into(),
        currency: "EUR".into(),
    })
    .unwrap();
    let answers = provider.query(&parts(&["NE555P", "LM358"])).unwrap();
    let ne555 = offers(&answers, "NE555P");
    assert_eq!(ne555[0].sku.as_deref(), Some("NE555P-TI"));
    assert_eq!(ne555[0].stock, Some(2500));
    assert_eq!(ne555[0].breaks.len(), 2);
    assert_eq!(answers.get("LM358"), Some(&Lookup::NotFound));
    let seen = server.seen.lock().unwrap();
    // Basic authentication with token:secret.
    assert!(seen[0]
        .head
        .to_ascii_lowercase()
        .contains("authorization: basic dg9ronnlyw=="));
    assert!(
        seen[1].line.contains("mpns%5B%5D=NE555P") && seen[1].line.contains("mpns%5B%5D=LM358")
    );
    assert!(
        seen[2].line.contains("symbols%5B%5D=NE555P-TI")
            && seen[2].line.contains("scope%5B%5D=prices")
    );
}

#[test]
fn an_own_source_gets_part_numbers_and_quantities_only() {
    let answer = r#"{"parts": [{"part_number": "NE555P", "offers": [{"part_number": "NE555P", "manufacturer": null, "sku": "A-1",
      "stock": 7, "lead_time": null, "currency": "EUR", "breaks": [{"quantity": 1, "unit_price": 0.3}], "minimum": null, "multiple": null, "url": null}]}]}"#;
    let server = serve(vec![("/prices", Some(200), answer.to_owned())]);
    let provider = CustomProvider::new(CustomConfig {
        url: format!("{}/prices", server.url),
        key: Some("secret-key".into()),
    })
    .unwrap();
    let answers = provider.query(&parts(&["NE555P", "LM358"])).unwrap();
    assert_eq!(offers(&answers, "NE555P")[0].stock, Some(7));
    assert_eq!(answers.get("LM358"), Some(&Lookup::NotFound));
    let seen = server.seen.lock().unwrap();
    assert!(seen[0]
        .head
        .to_ascii_lowercase()
        .contains("authorization: bearer secret-key"));
    let body: serde_json::Value = serde_json::from_str(&seen[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"format": 1, "parts": [
            {"part_number": "NE555P", "quantity": 10},
            {"part_number": "LM358", "quantity": 10}
        ]})
    );
}

fn mouser(server: &Server) -> MouserProvider {
    MouserProvider::new(MouserConfig {
        base_url: server.url.clone(),
        key: "K".into(),
    })
    .unwrap()
    .with_timeout(Duration::from_millis(500))
}

#[test]
fn failures_have_their_own_codes() {
    for (status, code) in [
        (429, "prices.rateLimited"),
        (401, "prices.unauthorized"),
        (500, "prices.http"),
    ] {
        let server = serve(vec![("/api", Some(status), "{}".to_owned())]);
        let error = mouser(&server).query(&parts(&["A"])).unwrap_err();
        assert_eq!(error.code(), code, "{status}");
    }
    let silent = serve(vec![("/api", None, String::new())]);
    assert_eq!(
        mouser(&silent).query(&parts(&["A"])).unwrap_err(),
        PriceError::Timeout
    );
    let garbage = serve(vec![("/api", Some(200), "<html>".to_owned())]);
    assert_eq!(
        mouser(&garbage).query(&parts(&["A"])).unwrap_err().code(),
        "prices.invalid"
    );
    // Nobody listens.
    let closed = MouserProvider::new(MouserConfig {
        base_url: "http://127.0.0.1:9".into(),
        key: "K".into(),
    })
    .unwrap();
    assert_eq!(
        closed.query(&parts(&["A"])).unwrap_err().code(),
        "prices.network"
    );
    assert_eq!(
        MouserProvider::new(MouserConfig {
            base_url: String::new(),
            key: " ".into()
        })
        .err(),
        Some(PriceError::NoKey)
    );
}

#[test]
fn without_consent_nothing_is_asked_and_revoking_stops_and_forgets() {
    let server = serve(vec![(
        "/api/v1/search/partnumber",
        Some(200),
        MOUSER_ANSWER.to_owned(),
    )]);
    let provider = mouser(&server);
    let mut store = PriceStore::default();
    let wanted = parts(&["NE555P"]);
    assert_eq!(
        fetch(
            &mut store,
            "mouser",
            &provider,
            &wanted,
            1000,
            MAX_AGE_SECONDS
        )
        .unwrap_err(),
        PriceError::NoConsent
    );
    assert!(server.seen.lock().unwrap().is_empty());

    store.agree("mouser");
    let first = fetch(
        &mut store,
        "mouser",
        &provider,
        &wanted,
        1000,
        MAX_AGE_SECONDS,
    )
    .unwrap();
    assert_eq!(first.asked, 1);
    assert_eq!(first.answers["NE555P"].fetched, 1000);
    // Within a day the stored answer is used, with its age.
    let again = fetch(
        &mut store,
        "mouser",
        &provider,
        &wanted,
        2000,
        MAX_AGE_SECONDS,
    )
    .unwrap();
    assert_eq!((again.asked, again.answers["NE555P"].fetched), (0, 1000));
    assert_eq!(server.seen.lock().unwrap().len(), 1);
    // After a day it is asked again.
    let later = fetch(
        &mut store,
        "mouser",
        &provider,
        &wanted,
        1000 + MAX_AGE_SECONDS,
        MAX_AGE_SECONDS,
    )
    .unwrap();
    assert_eq!(later.asked, 1);
    assert_eq!(server.seen.lock().unwrap().len(), 2);

    store.revoke("mouser");
    assert!(!store.cache.contains_key("mouser"));
    assert_eq!(
        fetch(
            &mut store,
            "mouser",
            &provider,
            &wanted,
            5000,
            MAX_AGE_SECONDS
        )
        .unwrap_err(),
        PriceError::NoConsent
    );
    assert_eq!(server.seen.lock().unwrap().len(), 2);
}
