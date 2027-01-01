//! Local Abu Store receipts. No search, network or payment dependencies.
mod store;
use base64::prelude::{BASE64_URL_SAFE_NO_PAD as B64, Engine as _};
use chrono::NaiveDate;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
pub use store::Store;

pub const PRODUCT: &str = "offline-personal-search";
pub const LIMIT: usize = 8192;
const SAMPLE: &str = include_str!("../fixtures/sample.pub");
const FORMAT: &str = "Invalid license. Use the original file or paste the complete code.";
const CONFIG: &str = "License verification is not configured for this build.";
const INVALID: &str = "Invalid signature. Recover the original license from Abu Store.";
const ENTITLEMENT: &str = "This license does not cover Offline Personal Search.";
pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy)]
pub struct Trust {
    commercial: bool,
    keys: &'static [(&'static str, &'static str)],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Claims {
    id: String,
    issued: String,
    purchase: Purchase,
    products: Vec<String>,
    scope: String,
}
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Purchase {
    Individual,
    Bundle,
}
#[derive(Serialize, Debug, PartialEq)]
pub struct Receipt {
    pub masked: String,
    pub issued: String,
    pub purchase: Purchase,
}

fn slug(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn key(raw: &str) -> Result<VerifyingKey> {
    let bytes = B64.decode(raw).map_err(|_| CONFIG)?;
    VerifyingKey::try_from(bytes.as_slice())
        .ok()
        .filter(|k| !k.is_weak())
        .ok_or(CONFIG)
}

impl Trust {
    pub fn development() -> Self {
        Self {
            commercial: false,
            keys: &[("sample-v1", SAMPLE)],
        }
    }
    pub fn commercial(keys: &'static [(&'static str, &'static str)]) -> Result<Self> {
        if !(1..=16).contains(&keys.len()) {
            return Err(CONFIG);
        }
        for (i, &(kid, raw)) in keys.iter().enumerate() {
            if !kid.starts_with("store-")
                || !slug(kid)
                || raw == SAMPLE
                || keys[..i].iter().any(|&(id, k)| id == kid || k == raw)
            {
                return Err(CONFIG);
            }
            key(raw)?;
        }
        Ok(Self {
            commercial: true,
            keys,
        })
    }

    pub fn allows_search(&self, active: bool) -> bool {
        !self.commercial || active
    }

    /// Authenticate the exact, domain-separated ASCII message before parsing claims.
    pub fn verify(&self, text: &str) -> Result<Receipt> {
        if text.len() > LIMIT {
            return Err("License exceeds 8 KiB.");
        }
        let (message, sig) = text.trim().rsplit_once('.').ok_or(FORMAT)?;
        let mut parts = message.split('.');
        let version = parts.next().ok_or(FORMAT)?;
        let kid = parts.next().ok_or(FORMAT)?;
        let body = parts.next().ok_or(FORMAT)?;
        if parts.next().is_some() || !slug(kid) || body.is_empty() || !version.starts_with("abu") {
            return Err(FORMAT);
        }
        if version != "abu1" {
            return Err("Unsupported license version. Check for an updated application.");
        }
        let raw = self
            .keys
            .iter()
            .find(|(id, _)| *id == kid)
            .ok_or("Unknown signing key. Check your application edition or contact Abu Store.")?
            .1;
        let signature =
            Signature::from_slice(&B64.decode(sig).map_err(|_| FORMAT)?).map_err(|_| FORMAT)?;
        key(raw)?
            .verify_strict(message.as_bytes(), &signature)
            .map_err(|_| INVALID)?;
        let claims: Claims =
            serde_json::from_slice(&B64.decode(body).map_err(|_| FORMAT)?).map_err(|_| FORMAT)?;
        if claims.scope
            != if self.commercial {
                "commercial"
            } else {
                "sample"
            }
        {
            return Err("License is for a different application edition.");
        }
        let products = &claims.products;
        if !slug(&claims.id)
            || claims.id.len() < 16
            || claims.issued.len() != 10
            || !claims
                .issued
                .parse::<NaiveDate>()
                .is_ok_and(|day| day.to_string() == claims.issued)
            || !(1..=64).contains(&products.len())
            || (claims.purchase == Purchase::Individual) != (products.len() == 1)
            || products
                .iter()
                .enumerate()
                .any(|(i, p)| !slug(p) || products[..i].contains(p))
        {
            return Err(FORMAT);
        }
        if !products.iter().any(|p| p == PRODUCT) {
            return Err(ENTITLEMENT);
        }
        Ok(Receipt {
            masked: format!("••••{}", &claims.id[claims.id.len() - 4..]),
            issued: claims.issued,
            purchase: claims.purchase,
        })
    }
}

#[cfg(test)]
mod tests;
