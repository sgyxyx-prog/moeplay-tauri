//! Lightweight S3-compatible object storage client with pure AWS SigV4 signing.
//!
//! Credentials (`access_key_id` / `secret_access_key`) are supplied per call
//! and never persisted or included in error messages.

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use reqwest::header::{AUTHORIZATION, HOST};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Duration;
use url::Url;

type HmacSha256 = Hmac<Sha256>;

/// Non-secret configuration for an S3-compatible bucket (AWS S3, R2, MinIO, B2, etc.).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct S3Config {
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    #[serde(default)]
    pub prefix: String,
}

/// Object metadata returned by [`list_objects`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct S3ObjectInfo {
    pub key: String,
    pub size: u64,
    pub last_modified: Option<String>,
    pub etag: Option<String>,
}

/// Deterministic AWS Signature Version 4 headers and intermediate values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedS3Headers {
    pub authorization: String,
    pub amz_date: String,
    pub payload_hash: String,
    pub host: String,
    pub canonical_request: String,
    pub string_to_sign: String,
    pub signature: String,
}

/// Sign an S3 HTTP request using AWS4-HMAC-SHA256.
pub fn sign_s3_request(
    method: &str,
    url: &Url,
    region: &str,
    access_key_id: &str,
    secret_access_key: &str,
    payload: &[u8],
    timestamp: DateTime<Utc>,
) -> Result<SignedS3Headers, String> {
    let method = method.trim().to_ascii_uppercase();
    let region = region.trim();
    let access_key_id = access_key_id.trim();
    if method.is_empty() {
        return Err("S3 signing failed: empty HTTP method".to_string());
    }
    if region.is_empty() {
        return Err("S3 signing failed: empty region".to_string());
    }
    if access_key_id.is_empty() || secret_access_key.is_empty() {
        return Err("S3 signing failed: missing credentials".to_string());
    }

    let host = url
        .host_str()
        .ok_or_else(|| "S3 signing failed: URL missing host".to_string())?;
    let host_header = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };

    let amz_date = timestamp.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = timestamp.format("%Y%m%d").to_string();
    let payload_hash = hex::encode(Sha256::digest(payload));

    let canonical_uri = canonicalize_uri(url.path());
    let canonical_querystring = canonicalize_query(url);
    let canonical_headers =
        format!("host:{host_header}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-content-sha256;x-amz-date";

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_querystring}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{region}/s3/aws4_request");
    let canonical_request_hash = hex::encode(Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign =
        format!("AWS4-HMAC-SHA256\n{amz_date}\n{credential_scope}\n{canonical_request_hash}");

    let k_date = hmac_sha256(
        format!("AWS4{secret_access_key}").as_bytes(),
        date_stamp.as_bytes(),
    )?;
    let k_region = hmac_sha256(&k_date, region.as_bytes())?;
    let k_service = hmac_sha256(&k_region, b"s3")?;
    let k_signing = hmac_sha256(&k_service, b"aws4_request")?;
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes())?);

    let authorization = format!(
        "AWS4-HMAC-SHA256 Credential={access_key_id}/{credential_scope}, SignedHeaders={signed_headers}, Signature={signature}"
    );

    Ok(SignedS3Headers {
        authorization,
        amz_date,
        payload_hash,
        host: host_header,
        canonical_request,
        string_to_sign,
        signature,
    })
}

/// Sign an Aliyun OSS request using official OSS4-HMAC-SHA256 (`aliyun_v4_request`).
/// Reference: Aliyun OSS Signature V4 specification.
pub fn sign_oss_v4_request(
    method: &str,
    url: &Url,
    bucket: &str,
    region: &str,
    access_key_id: &str,
    secret_access_key: &str,
    payload: &[u8],
    timestamp: DateTime<Utc>,
) -> Result<SignedS3Headers, String> {
    let method = method.trim().to_ascii_uppercase();
    let bucket = bucket.trim();
    let region = region.trim().trim_start_matches("oss-");
    let access_key_id = access_key_id.trim();
    if method.is_empty() || bucket.is_empty() || region.is_empty() {
        return Err("OSS signing failed: missing method, bucket, or region".to_string());
    }
    if access_key_id.is_empty() || secret_access_key.is_empty() {
        return Err("OSS signing failed: missing credentials".to_string());
    }

    let host = url
        .host_str()
        .ok_or_else(|| "OSS signing failed: URL missing host".to_string())?;
    let host_header = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_string(),
    };

    let oss_date = timestamp.format("%Y%m%dT%H%M%SZ").to_string();
    let date_stamp = timestamp.format("%Y%m%d").to_string();
    let payload_hash = hex::encode(Sha256::digest(payload));

    // OSS V4 canonical URI always begins with `/<bucket>/...` even on virtual-hosted endpoints.
    let raw_path = canonicalize_uri(url.path());
    let bucket_prefix = format!("/{bucket}/");
    let canonical_uri = if raw_path == format!("/{bucket}") || raw_path.starts_with(&bucket_prefix)
    {
        raw_path
    } else if raw_path == "/" {
        format!("/{bucket}/")
    } else {
        format!("/{bucket}{raw_path}")
    };
    let canonical_querystring = canonicalize_query(url);
    let canonical_headers =
        format!("host:{host_header}\nx-oss-content-sha256:{payload_hash}\nx-oss-date:{oss_date}\n");
    let signed_headers = "host;x-oss-content-sha256;x-oss-date";

    let canonical_request = format!(
        "{method}\n{canonical_uri}\n{canonical_querystring}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let credential_scope = format!("{date_stamp}/{region}/oss/aliyun_v4_request");
    let canonical_request_hash = hex::encode(Sha256::digest(canonical_request.as_bytes()));
    let string_to_sign =
        format!("OSS4-HMAC-SHA256\n{oss_date}\n{credential_scope}\n{canonical_request_hash}");

    let k_date = hmac_sha256(
        format!("aliyun_v4{secret_access_key}").as_bytes(),
        date_stamp.as_bytes(),
    )?;
    let k_region = hmac_sha256(&k_date, region.as_bytes())?;
    let k_service = hmac_sha256(&k_region, b"oss")?;
    let k_signing = hmac_sha256(&k_service, b"aliyun_v4_request")?;
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes())?);

    let authorization = format!(
        "OSS4-HMAC-SHA256 Credential={access_key_id}/{credential_scope},AdditionalHeaders=host,Signature={signature}"
    );

    Ok(SignedS3Headers {
        authorization,
        amz_date: oss_date,
        payload_hash,
        host: host_header,
        canonical_request,
        string_to_sign,
        signature,
    })
}

/// Build an Aliyun OSS object URL: uses virtual-hosted style (`https://<bucket>.<endpoint>/<key>`)
/// for `*.aliyuncs.com` endpoints (required by Aliyun OSS), while allowing path-style URLs for
/// localhost/IP test mocks.
pub fn build_oss_object_url(config: &S3Config, key: &str) -> Result<Url, String> {
    let clean_key = normalize_key_segment_path(key)?;
    if clean_key.is_empty() {
        return Err("OSS object key must not be empty".to_string());
    }
    let endpoint = config.endpoint.trim();
    let bucket = config.bucket.trim();
    if bucket.is_empty() || bucket.contains('/') || bucket.contains('\\') || bucket == ".." {
        return Err("OSS bucket name is invalid".to_string());
    }
    let mut url = Url::parse(endpoint).map_err(|_| "OSS endpoint URL is invalid".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("OSS endpoint must use http or https".to_string());
    }
    let encoded_key = clean_key
        .split('/')
        .map(aws_uri_encode)
        .collect::<Vec<_>>()
        .join("/");
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    if host.ends_with(".aliyuncs.com") {
        let virtual_host = if host.starts_with(&format!("{}.", bucket.to_ascii_lowercase())) {
            host
        } else {
            format!("{bucket}.{host}")
        };
        url.set_host(Some(&virtual_host))
            .map_err(|_| "OSS virtual host is invalid".to_string())?;
        url.set_path(&format!("/{encoded_key}"));
    } else {
        let base_path = url.path().trim_end_matches('/');
        url.set_path(&format!("{base_path}/{bucket}/{encoded_key}"));
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

/// Upload an object to Aliyun OSS via `PUT` signed with `OSS4-HMAC-SHA256`.
pub async fn put_oss_object(
    config: &S3Config,
    access_key_id: &str,
    secret_access_key: &str,
    key: &str,
    body: Vec<u8>,
) -> Result<(), String> {
    let url = build_oss_object_url(config, key)?;
    let signed = sign_oss_v4_request(
        "PUT",
        &url,
        &config.bucket,
        &config.region,
        access_key_id,
        secret_access_key,
        &body,
        Utc::now(),
    )?;
    let client = build_client()?;
    let response = client
        .put(url)
        .header(HOST, &signed.host)
        .header("x-oss-date", &signed.amz_date)
        .header("x-oss-content-sha256", &signed.payload_hash)
        .header(AUTHORIZATION, &signed.authorization)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("OSS PUT request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("OSS PUT failed with HTTP {}", response.status()));
    }
    Ok(())
}

/// Download an object from Aliyun OSS via `GET` signed with `OSS4-HMAC-SHA256`.
pub async fn get_oss_object(
    config: &S3Config,
    access_key_id: &str,
    secret_access_key: &str,
    key: &str,
) -> Result<Vec<u8>, String> {
    let url = build_oss_object_url(config, key)?;
    let signed = sign_oss_v4_request(
        "GET",
        &url,
        &config.bucket,
        &config.region,
        access_key_id,
        secret_access_key,
        &[],
        Utc::now(),
    )?;
    let client = build_client()?;
    let response = client
        .get(url)
        .header(HOST, &signed.host)
        .header("x-oss-date", &signed.amz_date)
        .header("x-oss-content-sha256", &signed.payload_hash)
        .header(AUTHORIZATION, &signed.authorization)
        .send()
        .await
        .map_err(|e| format!("OSS GET request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("OSS GET failed with HTTP {}", response.status()));
    }
    response
        .bytes()
        .await
        .map(|b| b.to_vec())
        .map_err(|e| format!("OSS GET body read failed: {e}"))
}

/// Join a bucket prefix and object name safely, rejecting `..` path traversal.
pub fn join_object_key(prefix: &str, name: &str) -> Result<String, String> {
    let clean_prefix = normalize_key_segment_path(prefix)?;
    let clean_name = normalize_key_segment_path(name)?;
    if clean_name.is_empty() {
        return Err("S3 object key must not be empty".to_string());
    }
    if clean_prefix.is_empty() {
        Ok(clean_name)
    } else {
        Ok(format!("{clean_prefix}/{clean_name}"))
    }
}

/// Upload an object via path-style S3 `PUT`.
pub async fn put_object(
    config: &S3Config,
    access_key_id: &str,
    secret_access_key: &str,
    key: &str,
    body: Vec<u8>,
) -> Result<(), String> {
    let url = build_object_url(config, key)?;
    let signed = sign_s3_request(
        "PUT",
        &url,
        &config.region,
        access_key_id,
        secret_access_key,
        &body,
        Utc::now(),
    )?;
    let client = build_client()?;
    let response = client
        .put(url)
        .header(HOST, &signed.host)
        .header("x-amz-date", &signed.amz_date)
        .header("x-amz-content-sha256", &signed.payload_hash)
        .header(AUTHORIZATION, &signed.authorization)
        .body(body)
        .send()
        .await
        .map_err(|e| format!("S3 PUT request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("S3 PUT failed with HTTP {}", response.status()));
    }
    Ok(())
}

/// Download an object via path-style S3 `GET`.
pub async fn get_object(
    config: &S3Config,
    access_key_id: &str,
    secret_access_key: &str,
    key: &str,
) -> Result<Vec<u8>, String> {
    let url = build_object_url(config, key)?;
    let signed = sign_s3_request(
        "GET",
        &url,
        &config.region,
        access_key_id,
        secret_access_key,
        &[],
        Utc::now(),
    )?;
    let client = build_client()?;
    let response = client
        .get(url)
        .header(HOST, &signed.host)
        .header("x-amz-date", &signed.amz_date)
        .header("x-amz-content-sha256", &signed.payload_hash)
        .header(AUTHORIZATION, &signed.authorization)
        .send()
        .await
        .map_err(|e| format!("S3 GET request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("S3 GET failed with HTTP {}", response.status()));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|e| format!("S3 GET body read failed: {e}"))?;
    Ok(bytes.to_vec())
}

/// List objects using S3 `ListObjectsV2`.
pub async fn list_objects(
    config: &S3Config,
    access_key_id: &str,
    secret_access_key: &str,
    sub_prefix: Option<&str>,
) -> Result<Vec<S3ObjectInfo>, String> {
    let effective_prefix = match sub_prefix {
        Some(sub) if !sub.trim().is_empty() => join_object_key(&config.prefix, sub)?,
        _ => normalize_key_segment_path(&config.prefix)?,
    };
    let url = build_list_url(config, &effective_prefix)?;
    let signed = sign_s3_request(
        "GET",
        &url,
        &config.region,
        access_key_id,
        secret_access_key,
        &[],
        Utc::now(),
    )?;
    let client = build_client()?;
    let response = client
        .get(url)
        .header(HOST, &signed.host)
        .header("x-amz-date", &signed.amz_date)
        .header("x-amz-content-sha256", &signed.payload_hash)
        .header(AUTHORIZATION, &signed.authorization)
        .send()
        .await
        .map_err(|e| format!("S3 LIST request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("S3 LIST failed with HTTP {}", response.status()));
    }
    let xml = response
        .text()
        .await
        .map_err(|e| format!("S3 LIST body read failed: {e}"))?;
    Ok(parse_list_objects_xml(&xml))
}

fn build_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))
}

fn validate_endpoint_and_bucket(config: &S3Config) -> Result<Url, String> {
    let endpoint = config.endpoint.trim();
    let bucket = config.bucket.trim();
    if bucket.is_empty() || bucket.contains('/') || bucket.contains('\\') || bucket == ".." {
        return Err("S3 bucket name is invalid".to_string());
    }
    let mut url = Url::parse(endpoint).map_err(|_| "S3 endpoint URL is invalid".to_string())?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("S3 endpoint must use http or https".to_string());
    }
    let base_path = url.path().trim_end_matches('/');
    let bucket_path = if base_path.is_empty() {
        format!("/{bucket}")
    } else {
        format!("{base_path}/{bucket}")
    };
    url.set_path(&bucket_path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

fn build_object_url(config: &S3Config, key: &str) -> Result<Url, String> {
    let clean_key = normalize_key_segment_path(key)?;
    if clean_key.is_empty() {
        return Err("S3 object key must not be empty".to_string());
    }
    let mut url = validate_endpoint_and_bucket(config)?;
    let encoded_key = clean_key
        .split('/')
        .map(aws_uri_encode)
        .collect::<Vec<_>>()
        .join("/");
    let path = format!("{}/{}", url.path().trim_end_matches('/'), encoded_key);
    url.set_path(&path);
    Ok(url)
}

fn build_list_url(config: &S3Config, prefix: &str) -> Result<Url, String> {
    let mut url = validate_endpoint_and_bucket(config)?;
    if prefix.is_empty() {
        url.set_query(Some("list-type=2"));
    } else {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("list-type", "2");
        pairs.append_pair("prefix", prefix);
    }
    Ok(url)
}

fn normalize_key_segment_path(input: &str) -> Result<String, String> {
    let unified = input.replace('\\', "/");
    let trimmed = unified.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    let mut segments = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." || seg.contains('\0') {
            return Err("S3 object key must not contain path traversal".to_string());
        }
        segments.push(seg);
    }
    Ok(segments.join("/"))
}

fn canonicalize_uri(path: &str) -> String {
    if path.is_empty() || path == "/" {
        return "/".to_string();
    }
    // `url::Url::path()` may already percent-encode UTF-8 bytes; decode first so
    // SigV4 never double-encodes segments.
    path.split('/')
        .map(|seg| {
            let decoded = urlencoding::decode(seg)
                .map(|cow| cow.into_owned())
                .unwrap_or_else(|_| seg.to_string());
            aws_uri_encode(&decoded)
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn canonicalize_query(url: &Url) -> String {
    let mut items: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (aws_uri_encode(&k), aws_uri_encode(&v)))
        .collect();
    items.sort();
    items
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn aws_uri_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let mut mac =
        HmacSha256::new_from_slice(key).map_err(|e| format!("HMAC initialization failed: {e}"))?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}

fn parse_list_objects_xml(xml: &str) -> Vec<S3ObjectInfo> {
    let mut objects = Vec::new();
    let mut cursor = xml;
    while let Some(start) = cursor.find("<Contents>") {
        let after_start = &cursor[start + "<Contents>".len()..];
        let Some(end) = after_start.find("</Contents>") else {
            break;
        };
        let block = &after_start[..end];
        if let Some(key) = extract_xml_tag(block, "Key") {
            let size = extract_xml_tag(block, "Size")
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            let last_modified = extract_xml_tag(block, "LastModified");
            let etag = extract_xml_tag(block, "ETag");
            objects.push(S3ObjectInfo {
                key,
                size,
                last_modified,
                etag,
            });
        }
        cursor = &after_start[end + "</Contents>".len()..];
    }
    objects
}

fn extract_xml_tag(block: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = block.find(&open)? + open.len();
    let rest = &block[start..];
    let end = rest.find(&close)?;
    Some(unescape_xml(&rest[..end]))
}

fn unescape_xml(input: &str) -> String {
    input
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use wiremock::matchers::{header_exists, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[test]
    fn sigv4_signature_is_deterministic_and_matches_canonical_derivation() {
        let url =
            Url::parse("https://s3.example.test/my-bucket/saves/slot%201.zip?list-type=2").unwrap();
        let ts = Utc.with_ymd_and_hms(2025, 1, 2, 3, 4, 5).unwrap();
        let body = b"hello-save";

        let signed = sign_s3_request(
            "PUT",
            &url,
            "us-east-1",
            "AKIAEXAMPLE",
            "SECRETEXAMPLE",
            body,
            ts,
        )
        .unwrap();

        let expected_payload_hash = hex::encode(Sha256::digest(body));
        assert_eq!(signed.amz_date, "20250102T030405Z");
        assert_eq!(signed.payload_hash, expected_payload_hash);
        assert!(signed.canonical_request.starts_with(
            "PUT\n/my-bucket/saves/slot%201.zip\nlist-type=2\nhost:s3.example.test\n"
        ));
        assert!(signed.authorization.starts_with(
            "AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20250102/us-east-1/s3/aws4_request, SignedHeaders=host;x-amz-content-sha256;x-amz-date, Signature="
        ));

        // Repeat invocation produces the exact same signature.
        let again = sign_s3_request(
            "PUT",
            &url,
            "us-east-1",
            "AKIAEXAMPLE",
            "SECRETEXAMPLE",
            body,
            ts,
        )
        .unwrap();
        assert_eq!(signed.signature, again.signature);

        // Verify independent step-by-step HMAC chain matches.
        let k1 = hmac_sha256(b"AWS4SECRETEXAMPLE", b"20250102").unwrap();
        let k2 = hmac_sha256(&k1, b"us-east-1").unwrap();
        let k3 = hmac_sha256(&k2, b"s3").unwrap();
        let k4 = hmac_sha256(&k3, b"aws4_request").unwrap();
        let expected_sig = hex::encode(hmac_sha256(&k4, signed.string_to_sign.as_bytes()).unwrap());
        assert_eq!(signed.signature, expected_sig);
        assert!(!signed.authorization.contains("SECRETEXAMPLE"));
    }

    #[tokio::test]
    async fn put_get_list_round_trip_and_error_propagation() {
        let server = MockServer::start().await;
        let cfg = S3Config {
            endpoint: server.uri(),
            bucket: "moeplay-saves".to_string(),
            region: "auto".to_string(),
            prefix: "backup".to_string(),
        };
        let key = join_object_key(&cfg.prefix, "game-1/snap.zip").unwrap();
        let payload = b"PK\x03\x04demo-zip".to_vec();
        let expected_hash = hex::encode(Sha256::digest(&payload));

        Mock::given(method("PUT"))
            .and(path("/moeplay-saves/backup/game-1/snap.zip"))
            .and(header_exists("authorization"))
            .and(header_exists("x-amz-date"))
            .and(wiremock::matchers::header(
                "x-amz-content-sha256",
                expected_hash.as_str(),
            ))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/moeplay-saves/backup/game-1/snap.zip"))
            .and(header_exists("authorization"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(payload.clone()))
            .mount(&server)
            .await;

        let list_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<ListBucketResult>
  <Contents>
    <Key>backup/game-1/snap.zip</Key>
    <Size>12</Size>
    <LastModified>2025-01-02T03:04:05Z</LastModified>
    <ETag>"abc"</ETag>
  </Contents>
  <Contents>
    <Key>backup/a&amp;b/千恋万花.zip</Key>
    <Size>99</Size>
  </Contents>
</ListBucketResult>"#;

        Mock::given(method("GET"))
            .and(path("/moeplay-saves"))
            .and(query_param("list-type", "2"))
            .and(query_param("prefix", "backup"))
            .and(header_exists("authorization"))
            .respond_with(ResponseTemplate::new(200).set_body_string(list_xml))
            .mount(&server)
            .await;

        Mock::given(method("GET"))
            .and(path("/moeplay-saves/backup/forbidden"))
            .respond_with(ResponseTemplate::new(403))
            .mount(&server)
            .await;

        Mock::given(method("PUT"))
            .and(path("/moeplay-saves/backup/fail"))
            .respond_with(ResponseTemplate::new(500))
            .mount(&server)
            .await;

        put_object(&cfg, "ak", "super-secret", &key, payload.clone())
            .await
            .unwrap();
        let downloaded = get_object(&cfg, "ak", "super-secret", &key).await.unwrap();
        assert_eq!(downloaded, payload);

        let listed = list_objects(&cfg, "ak", "super-secret", None)
            .await
            .unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].key, "backup/game-1/snap.zip");
        assert_eq!(listed[0].size, 12);
        assert_eq!(listed[1].key, "backup/a&b/千恋万花.zip");
        assert_eq!(listed[1].size, 99);

        let err_403 = get_object(&cfg, "ak", "super-secret", "backup/forbidden")
            .await
            .unwrap_err();
        assert!(err_403.contains("403"));
        assert!(!err_403.contains("super-secret"));

        let err_500 = put_object(&cfg, "ak", "super-secret", "backup/fail", b"x".to_vec())
            .await
            .unwrap_err();
        assert!(err_500.contains("500"));
        assert!(!err_500.contains("super-secret"));

        assert!(join_object_key("backup", "../escape").is_err());
    }
}
