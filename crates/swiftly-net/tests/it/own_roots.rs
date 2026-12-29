//! A certificate authority the user added, as PEM and as DER. Real local https services (127.0.0.1) and the default transport.
#![cfg(feature = "reqwest")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject;
use swiftly_net::{
    CertificateReason, ErrorKind, HttpRequest, HttpTransport, Method, ReqwestTransport, TlsOptions,
    TransportConfig, Url,
};

use crate::local_services::{Service, reply};

fn transport(roots: Vec<Vec<u8>>) -> ReqwestTransport {
    ReqwestTransport::with_tls(
        TransportConfig::default(),
        &TlsOptions {
            extra_roots: roots,
            ..TlsOptions::default()
        },
    )
    .expect("a transport starts with any file")
}

/// The answer of `service` to a client that trusts `roots` besides the system.
async fn asked(service: &Service, roots: Vec<Vec<u8>>) -> Result<u16, ErrorKind> {
    let t = transport(roots);
    let url = Url::parse(&format!("https://127.0.0.1:{}/", service.port)).expect("url");
    t.send(HttpRequest::new(Method::Get, url))
        .await
        .map(|a| a.status)
}

fn https() -> (Service, Vec<u8>) {
    let service = Service::https(|_| reply("200 OK", "", "{}"));
    let der = CertificateDer::from_pem_slice(service.certificate.as_bytes())
        .expect("certificate")
        .to_vec();
    (service, der)
}

#[tokio::test]
async fn a_certificate_counts_as_pem_and_as_der() {
    let (service, der) = https();
    let pem = service.certificate.clone().into_bytes();
    let mut with_words = b"Made by hand\n".to_vec();
    with_words.extend_from_slice(&pem);
    for (name, roots) in [("pem", pem), ("der", der), ("pem after words", with_words)] {
        assert_eq!(asked(&service, vec![roots]).await, Ok(200), "{name}");
    }
}

/// Bytes that are no certificate neither stop the start nor open anything, and the others still count.
#[tokio::test]
async fn a_file_that_is_no_certificate_is_left_out() {
    let (service, der) = https();
    let cut = der[..der.len() / 2].to_vec();
    for wrong in [Vec::new(), b"no certificate".to_vec(), cut] {
        let answer = asked(&service, vec![wrong.clone()]).await;
        assert!(
            matches!(
                answer,
                Err(ErrorKind::Certificate(
                    CertificateReason::NotTrusted | CertificateReason::Otherwise
                ))
            ),
            "{answer:?}"
        );
        assert_eq!(asked(&service, vec![wrong, der.clone()]).await, Ok(200));
    }
}

/// A PEM file with broken certificates: the transport starts, the good ones count, and the reason names the certificate only.
#[tokio::test]
async fn a_broken_pem_certificate_costs_only_itself() {
    const END: &str = "-----END CERTIFICATE-----";
    let (service, _) = https();
    let (other, _) = https();
    let (good, second) = (service.certificate.as_str(), other.certificate.as_str());
    let endless = second.split(END).next().unwrap().to_owned();
    // Valid Base64, but no certificate; and no Base64 at all.
    let nothing = format!("-----BEGIN CERTIFICATE-----\nbWFkZS11cA==\n{END}\n");
    let broken = format!("-----BEGIN CERTIFICATE-----\nmade-up*%\n{END}\n");
    let unread = "certificate 1 cannot be read";
    for (bad, reason) in [
        (&broken, unread),
        (&nothing, unread),
        (&endless, "certificate 1 has no END line"),
    ] {
        let alone = transport(vec![bad.clone().into_bytes()]);
        assert_eq!(alone.left_out(), [reason]);
        let refused = asked(&service, vec![bad.clone().into_bytes()]).await;
        assert!(matches!(refused, Err(ErrorKind::Certificate(_))));
        // Before, between and after good ones.
        let first = format!("{bad}{good}").into_bytes();
        assert_eq!(transport(vec![first.clone()]).left_out(), [reason]);
        assert_eq!(asked(&service, vec![first]).await, Ok(200), "{reason}");
        let between = format!("{second}{bad}{good}").into_bytes();
        assert_eq!(transport(vec![between.clone()]).left_out().len(), 1);
        for server in [&service, &other] {
            assert_eq!(asked(server, vec![between.clone()]).await, Ok(200));
        }
        let last = format!("{good}{bad}").into_bytes();
        assert_eq!(asked(&service, vec![last]).await, Ok(200), "{reason}");
    }
    let both = transport(vec![format!("{good}{second}").into_bytes()]);
    assert_eq!(both.left_out(), Vec::<String>::new());
    let kind = ["PRIVATE", "KEY"].join(" ");
    let key = format!("-----BEGIN {kind}-----\nbWFkZS11cA==\n-----END {kind}-----\n").into_bytes();
    assert_eq!(
        transport(vec![key]).left_out(),
        ["the PEM file holds no certificate"]
    );
    assert_eq!(
        transport(vec![b"no certificate".to_vec()]).left_out(),
        [unread]
    );
}
