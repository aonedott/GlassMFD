#![cfg(windows)]
use glasspit::http2::{GrpcClient, Header, Hpack};
use glasspit::schema::decode;
use serde_json::Value;
use std::time::Duration;

fn hex(s: &str) -> Vec<u8> {
    let s = s.replace(' ', "");
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn show(l: Vec<Header>) -> String {
    l.iter().map(|h| format!("{}={};", h.0, h.1)).collect()
}

/// The worked examples from RFC 7541 appendix C.4 and C.6.
#[test]
fn header_compression() {
    assert!(Hpack::table_is_complete());
    let mut hp = Hpack::default();
    assert_eq!(show(hp.decode(&hex("828684418cf1e3c2e5f23a6ba0ab90f4ff")).unwrap()), ":method=GET;:scheme=http;:path=/;:authority=www.example.com;");
    assert_eq!(show(hp.decode(&hex("828684be5886a8eb10649cbf")).unwrap()), ":method=GET;:scheme=http;:path=/;:authority=www.example.com;cache-control=no-cache;");
    let c61 = "488264025885aec3771a4b6196d07abe941054d444a8200595040b8166e082a62d1bff6e919d29ad171863c78f0b97c8e9ae82ae43d3";
    let want = ":status=302;cache-control=private;date=Mon, 21 Oct 2013 20:13:21 GMT;location=https://www.example.com;";
    assert_eq!(show(Hpack::default().decode(&hex(c61)).unwrap()), want);
}

/// Bytes written by hand.
#[test]
fn protobuf() {
    let v = decode("Vitals", &hex("0a0a 0d0000c842 150000c842 3005 3d00007042")).unwrap();
    assert!(v["health"]["max"] == 100.0 && v["heart_rate"] == 60.0, "decodes nested floats and skips unknown fields");
    let empty = decode("Vehicle", &[]).unwrap();
    assert!(!empty.contains_key("health"), "optional fields stay absent");
    assert_eq!(empty["lights_enabled"], false, "plain fields default to false");
    assert_eq!(decode("Gauge", &hex("0dffff7f7f")).unwrap()["current"], Value::Null, "largest float becomes null");
    let shaking = decode("Frame", &hex("3a05 2d0000003f")).unwrap();
    assert_eq!(shaking["force_feedback"]["stick_shaker"], 0.5, "the stall warning is read");
    assert_eq!(decode("Shields", &hex("1208 0000803f 0000003f")).unwrap()["faces"].as_array().unwrap().len(), 2, "packed shield faces");
    assert!(decode("Vitals", &hex("0aff01")).is_err(), "truncated message is rejected");
}

/// Not a gRPC service, but it checks framing, header compression and multiplexing against the reference HTTP/2 server.
#[test]
fn reference_server() {
    let (c, time) = (GrpcClient::connect("nghttp2.org", 80, "").unwrap(), Duration::from_secs(10));
    let two = [c.start("/no-such-page", &[], None), c.start("/no-such-page-2", &[], None)];
    for call in two {
        assert_eq!(call.wait(time).unwrap().message, "HTTP 404", "two streams at once");
    }
    assert_eq!(c.unary("/no-such-page", &[], time).message, "HTTP 404", "later stream");
}
