# Offline licensing and Abu Store

## Activate or recover

This distribution is a development edition. Search is unlocked. It accepts only synthetic sample licenses. There is no active checkout, production verifier key, account or subscription. Never send a payment or enter payment details here.

Open **Settings → License and purchases**, or select the section with **Jump to section**. The status shows the edition and, when activated, the product, purchase type, last four ID characters and issue date. No license is required to use privacy tools.

1. Keep your original receipt somewhere private outside indexed folders. Select one UTF-8 `.abu-license` or plain-text file, or paste the whole code. Leave the other input empty. The limit is 8 KiB.
2. Select **Activate license**. The application verifies locally. In this edition you can try [a synthetic individual receipt](../crates/licensing/fixtures/individual.txt) or [a synthetic bundle](../crates/licensing/fixtures/bundle.txt).
3. To change licenses, submit the new one and confirm **Replace license**. A validation failure leaves the current license intact. **Remove license** requires confirmation and only removes this edition's local activation. Keep your original for recovery.
4. For a missing, invalid or damaged license, import your original code again. Check the application edition and product. For an unsupported version or unknown issuer key, use an official build that supports the receipt. Ask Abu Store to reissue a lost receipt against your purchase record. Never send paths, documents, search data or card details. Support and purchase links appear only when configured.

An external link opens the system browser on request. Opening a page, completing a redirect or returning to the app never unlocks search. Verification works without the browser, a network, a device identifier or a recurring check.

## Signed format v1

The wire format is a single ASCII line, with optional surrounding whitespace.

```text
abu1.<kid>.<payload>.<signature>
```

Use unpadded Base64URL for the payload and the 64-byte Ed25519 signature. Sign the exact ASCII bytes of the first three segments including both dots, with no terminating newline. The payload encodes UTF-8 JSON. Verification authenticates the wire bytes before deserialization. Do not regenerate JSON during verification.

Illustrative **unsigned** payload for a one-time application purchase

```json
{
  "id": "example-810eac001729",
  "issued": "2026-02-14",
  "scope": "sample",
  "purchase": "individual",
  "products": ["offline-personal-search"]
}
```

- The issuer assigns a unique opaque ID of 16–64 ASCII letters, digits or hyphens. Never put email addresses, names, order details, hardware IDs or secrets in these fields. The issue date is an ISO calendar date. It does not impose an expiration, update period or clock requirement.
- Individual purchases have exactly one product. Bundles have 2–64 distinct products. The list must explicitly include `offline-personal-search`. No wildcard entitlements. Product and key IDs use the same character set as the ID and are 1–64 characters. Unknown or duplicate JSON fields and unsupported purchase types are rejected.
- The sample issuer has key ID `sample-v1` and scope `sample`. Commercial receipts require scope `commercial` and an embedded, approved `store-` key ID. The product list is the complete v1 entitlement. Version pricing and paid-update rules are undecided. Extend the format with a new authenticated version and explicit compatibility tests if required.
- The signature authenticates a purchase grant. It provides no confidentiality. A copy can be shared. Offline checks cannot remotely revoke receipts, count installations, reliably detect local tampering with a binary, or validate a refund. Never rely on this mechanism as a security boundary protecting personal data.

## Deployment boundaries

The default build, including an optimized release without the commercial feature, remains unlocked. The automated probe uses a separate verification profile. It installs and removes a synthetic receipt on a disposable fixture. The production isolation check rejects embedded sample receipt strings.

The explicit `offline-search/commercial` Cargo feature selects enforcement. The build script validates the public key table in [distribution.rs](../src-tauri/src/distribution.rs) and rejects an empty or invalid configuration. Probe and commercial features are mutually exclusive. Use only reviewed public verification keys. The sample key is prohibited even under a new ID. Configuration changes require rebuilding. There is no runtime environment override. Do not ship an ordinary CI binary as a commercial product.

For rotation, assign a new ID and add its raw 32-byte Ed25519 public key in unpadded Base64URL. Ship support before issuing receipts with that key. Retain previous keys for valid existing purchases. If a key is compromised, plan a replacement build and secure receipt reissue. Previously distributed offline binaries keep their own trust tables. Installer signing and update trust must use separate keys and policies.

## Future storefront fulfillment

1. Configure the verified official HTTPS host list, product page and recovery page in [license.rs](../src-tauri/src/license.rs). No domains have been assumed. Use stable static paths on trusted hosts, without redirect parameters, credentials, encoded segments, query strings, fragments or custom ports. Review redirects on the website too. The app sends only an operation enum and opens the configured site. Provider checkout links remain on Abu Store.
2. Arrange separate fulfillment after provider onboarding. On the merchant side, verify payment with the provider, confirm the merchant, successful settlement, expected catalog items, amount and currency, and process each order idempotently. Map the verified catalog item to a fixed product list. Ignore customer-supplied entitlement fields and browser callbacks.
3. Authorize a controlled issuer outside the app and public CI to sign the grant. Protect private material in separate restricted signing infrastructure. Keep only necessary purchase-to-license records for support and securely deliver the file and copyable code. A reissue requires independent evidence of purchase. No issuer or webhook is deployed here.

## Commercial readiness

| State                           | Items                                                                                                                                                                                      |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Implemented                     | Local verification, individual and bundle entitlements, activation, replacement, recovery guidance, removal, build separation and optional browser handoff                                 |
| External configuration required | Verified site and support destinations, product catalog, public keys, private issuer controls, receipt delivery, reissue and incident procedures                                           |
| Decisions and possible costs    | Merchant terms and transaction fees, secure signing and fulfillment operations, platform certificates and distribution. No expenses authorized or incurred in Phase 18                     |
| Phase 19 recommendation         | Verify release provenance and offline installed activation on disposable hosts, keep distribution and update signing independent, and test rollback and key rotation before selling builds |
