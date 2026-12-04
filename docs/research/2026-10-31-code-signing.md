<!-- Research by Muse Code for Claude, 2026-10-31; the top claims (Certum Open Source price and rules, SSL.com IV and eSigner prices) were checked on the vendors' own pages. Decision context: memory and SPEC.md (licence GPL-3.0-or-later; the app is free, optional donations; SignPath first). Prices change: re-check before buying. -->

# Paid Windows code signing fallback for Kalem — recon report

Context: free GPLv3 Tauri app, 2× NSIS .exe, maintainer = individual in Indonesia, moving to GitHub Actions. Plan A = SignPath Foundation free OSS signing; this is plan B. Azure Artifact Signing excluded (individuals US/Canada only).
Research date: 2026-10-31. Every price/rule cites its source URL + read date. [UNCONFIRMED] = not confirmed on the seller's/authority's own page.

## Comparison table

| Vendor / product | OV/EV | Individual OK? | Docs for Indonesian individual | Price 1y | Price 3y (per yr) | Key storage | CI-ready? | Notes |
|---|---|---|---|---|---|---|---|---|
| Certum Open Source Code Signing, cloud (SimplySign) | OV-equivalent, individuals only, non-commercial | Yes | ID verification (automatic recommended, or notarial, or selfie-with-ID) + utility bill in own name + public project URL showing maintainer link [S4] | from $58 ($ store) / €49 (EU shop) [S1][S2] | 2/3y products exist; free reissues; per-yr 3y rate not verified [S1] | SimplySign cloud, no hardware | Yes, via community tooling: jsign over PKCS#11 headless on Linux/GHA [UNCONFIRMED on vendor page — S13][S14] | Cheapest. Cert shows "Open Source Developer, \<name\>" [S4]. Commercial use = revocation [S4]. Same Windows trust as Standard (vendor lists SmartScreen reputation as feature [S1]) |
| Certum Standard Code Signing, cloud | OV, individuals or orgs | Yes | Same as above minus project URL [S4] | from $249 / €209 [S1][S2] | Same reissue note as above | SimplySign cloud | Same as above | Fallback if OSS rejected or project ever commercial |
| Certum Standard set (card+reader, shipped) | OV | Yes | Same [S4] | from $189 / €169 [S1][S2] | Same | Physical crypto card | Poor (needs card on runner) | Avoid: shipping to Indonesia + no CI benefit |
| Sectigo OV/IV via resellers (SSLDragon, SSL2BUY, CheapSSLShop) | OV/IV | Yes | Gov photo ID + notarized ID + non-financial address doc + phone verification via directories [S5][S6] | cheapest found $219 (SSLDragon) [S7]; others $300–325 [S8][S9] | cheapest found $225/yr (SSL2BUY) / $226.67/yr (CheapSSLShop) [S8][S9] | USB token shipped (SafeNet); intl shipping ~$130 [UNCONFIRMED — reseller S10]; install on own HSM possible | Poor with token (self-hosted runner + USB); cloud option not verified [UNCONFIRMED] | Sectigo official FAQ confirms OV for individuals + legal/DBA name rules [S11] |
| SSL.com IV + eSigner | IV (=OV for individuals) | Yes, explicitly marketed to indie/OSS devs [S12] | Gov photo ID front+back + selfie-with-ID, possible video call; no business registration [S12] | $129 cert [S12] + $180/yr eSigner Tier 1 (240 signings/yr, $1 overage; first 30 days free unlimited) [S3] ≈ $309 yr 1 | cert $109.65/yr on 3y term [S12]; eSigner still annual | eSigner cloud HSM; or +$379 YubiKey token [S12] | Best: first-party GitHub Action + CodeSignTool (TOTP secret in repo secrets), jsign supports eSigner [S3][S15] | Publisher = verified personal name [S12]. Confirm Indonesian ID acceptance pre-purchase [UNCONFIRMED] |
| SSL.com OV + eSigner | OV (orgs) | No — needs org | Business registration etc. | $129 cert [S16] + eSigner as above | $109.65/yr cert [S16] | Same | Same | Only relevant after registering a company |
| DigiCert OV (via resellers) | OV | Reseller claims yes [UNCONFIRMED on DigiCert's own page — S17] | Notarized docs expected [UNCONFIRMED] | $438 (CheapSSLSecurity) / $400 (SSLDragon); vendor datasheet $499 [S17][S7][S18] | ~$406/yr (CheapSSLSecurity) [S17] | Token (ships; intl ~$50 [UNCONFIRMED — S19]) or KeyLocker cloud (~$65/mo, 1000 ops/yr [UNCONFIRMED — S20]) | KeyLocker yes (GHA support); token poor | Premium price, zero SmartScreen advantage over OV since 2024. Not recommended here |
| GlobalSign OV (via resellers) | OV | Historically yes (2010 vendor press release); current status unclear [UNCONFIRMED — S21] | Historically notarized form + phone call [UNCONFIRMED] | ~$434–450 (resellers) [S22][S23]; vendor page shows $529 [ambiguous which product — S24] | Not verified | Token or HSM [UNCONFIRMED detail] | Not verified | Effectively org-oriented now; verify eligibility before considering |
| Others in MS trusted-root program | — | None found selling OV to individuals (Entrust etc. org-only) [UNCONFIRMED — absence of evidence] | — | — | — | — | — | The realistic individual market is Certum, Sectigo/Comodo, SSL.com |

Renewal price: no CA publishes a distinct renewal price; renewals re-buy at then-current list price (Certum OSS $29 "code" item is activation for existing card holders, not a renewal SKU [S1]). Treat renewal = same as 1y price [UNCONFIRMED as policy].

## Ranked recommendations

1. Certum Open Source Code Signing in the cloud (~$58/yr or €49/yr). Cheapest by 4–5×; GPLv3 Kalem qualifies; individuals-only product so no company needed; cloud key avoids token shipping/customs to Indonesia entirely; CI on Linux/GHA is proven via jsign + SimplySign (community projects run this headless). Publisher shows "Open Source Developer, \<legal name\>" — fine for a free OSS tool. Caveats: reputation starts at zero like everything else; CI tooling is community-built, not first-party; certificate revoked if ever used commercially.
2. SSL.com IV ($129/yr) + eSigner Tier 1 ($180/yr) ≈ $309/yr. Pick if Certum validation fails for Indonesia or first-party CI matters more than cost: official GitHub Action, CodeSignTool with TOTP secret in repo secrets, no hardware, explicit individual support, publisher = legal name. 240 signings/yr is plenty for 2 installers. Confirm Indonesian ID acceptance with SSL.com before paying.
3. Sectigo OV/IV via cheapest reseller (~$219–225/yr) + token with international shipping (~$130 [UNCONFIRMED]). Only if both cloud options fail validation: same Windows trust, but USB token kills hosted-CI signing (self-hosted runner + USB passthrough), notarized docs + phone-directory checks are the heaviest of the three, and total year-1 cost approaches SSL.com with a worse setup.

Do not buy EV from anyone for Kalem: since 2024 EV gives no SmartScreen advantage (see below), costs 2–3×, and EV is org-oriented. Revisit only for kernel drivers (not applicable).

## Validity rules (2026)

- Hardware-key rule since 2023-06-01: every publicly trusted code-signing private key must be generated and kept on hardware (FIPS 140-2 Level 2 or CC EAL 4+) — no exportable PFX files. Cloud HSM (SimplySign, eSigner, KeyLocker) satisfies this; so does a USB token [S25][S1].
- Max lifetime now 459–460 days for certificates issued on/after 2026-02-27/03-01 (CA/B Forum Ballot CSC-31; Certum issues at 459 days) for OV and EV alike [S1][S26][S27]. Was 39 months.
- What it means: renew about yearly; "2/3-year" plans are subscriptions with free annual reissues (Certum states this explicitly [S1]); each reissue = new certificate. Timestamp every signature (Certum: time.certum.pl; SSL.com: free service) so already-released installers stay valid after the cert expires [UNCONFIRMED on vendor pages — S28][S29].

## SmartScreen reality

- Day one: signing removes "Unknown publisher" but SmartScreen still warns on new/unrecognized binaries until reputation builds — for OV and EV alike [S30][S31].
- EV no longer helps: Microsoft removed the EV instant-reputation bypass in 2024 (EV OIDs out of the Trusted Root Program; CCADB stopped EV audits). Microsoft's own developer page says EV is "same as OV since 2024 — no longer instant bypass" [S31].
- Reputation = certificate reputation + per-file-hash reputation; builds through download volume, install telemetry, and time; every new build starts with zero hash reputation [S30][S32].
- Renewal resets certificate reputation (new thumbprint = new identity; no Microsoft transfer process [UNCONFIRMED on Microsoft's own page — S33]); mitigation: re-sign a previously released, already-trusted installer with the new cert to bootstrap [S34]. With ~yearly renewals now, expect a recurring ramp-up per cycle.

## Publisher name + company question

- Individual certificates show the individual's legal name; a project/brand name ("Kalem") appears only if it is a registered DBA/trade name or company (Sectigo official FAQ [S11]). Certum OSS shows "Open Source Developer, \<name\>" [S4].
- Registering a PT Perorangan later allows an OV cert in the company name (and EV becomes possible), at the cost of org validation (registration docs, address, phone) and re-building SmartScreen reputation under the new identity [company-process specifics UNCONFIRMED]. No urgency: ship as individual first, switch publisher identity only if/when the project commercializes.

## Risks / gotchas

- Indonesian-individual validation friction: utility bill must be in the applicant's own name (kos/contractor housing can fail this); Sectigo leans on phone-directory checks; SSL.com may require a video call; Certum's automatic check may fail on Indonesian IDs (fallback: notarial or selfie-with-ID path exists [S4]). Confirm document acceptance with the chosen CA before paying.
- Certum payment reportedly Visa/Mastercard-only via Autopay [UNCONFIRMED — third-party report 2026-06, S35].
- Token route (Sectigo/DigiCert/GlobalSign): courier fees, Indonesia import duty/tax, delivery loss risk, and no hosted-CI signing — the main reason cloud options rank higher.
- Certum OSS = non-commercial only; adding any paid tier later forces migration to Standard (new identity, reputation restart) [S4].
- Budget for reputation ramps, not just money: each yearly renewal and each new binary restarts part of SmartScreen trust; keep a predictable release cadence and always timestamp.
- Smart App Control may block low-reputation binaries even when signed [UNCONFIRMED detail — flagged, not verified].

## Sources (all read 2026-10-31)

- [S1] Certum $ store, code signing listing (vendor page): OSS cloud from $58, Standard cloud from $249, EV cloud from $459, Standard set from $189, EV set from $429, OSS set from $89, OSS code $29, Standard e-code from $169, EV code from $399; 459-day max from 2026-02-27; free reissues — https://certum.store/code-signing.html
- [S2] Certum EU shop (vendor page): OSS cloud from €49, Standard cloud from €209, EV cloud from €379, Standard set from €169 — https://shop.certum.eu/code-signing.html
- [S3] SSL.com eSigner pricing (vendor page): 30 days free unlimited; IV/OV Tier 1 $20/mo or $180/yr ($15/mo), 240 signings, $1 overage; CI/CD automation supported — https://www.ssl.com/guide/esigner-pricing/
- [S4] Certum support, required documents (vendor page): identity methods, utility bill, OSS project URL rule, individuals-only, "Open Source Developer" fields, commercial-use revocation — https://support.certum.eu/en/code-signing-required-documents/
- [S5] SectigoStore help, IV code signing (reseller page): ID + notarized docs + address doc — https://help.sectigostore.com/support/solutions/articles/22000266024-individual-validation-iv-code-signing
- [S6] SSLmentor Sectigo validation (reseller page): docs + D&B phone check for individuals — https://www.sslmentor.com/sectigo/sectigocode
- [S7] SSLDragon code signing comparison (reseller page): Sectigo OV/IV $219/yr, Sectigo EV $287/yr, DigiCert OV $400/yr, EV $685/yr — https://www.ssldragon.com/ssl-certificates/code-signing/
- [S8] SSL2BUY Sectigo OV (reseller page): 1y $300, 2y $250/yr, 3y $225/yr — https://www.ssl2buy.com/sectigo-code-signing-certificate.php
- [S9] CheapSSLShop Sectigo OV (reseller page): 1y $325, 2y $275/yr, 3y $226.67/yr — https://www.cheapsslshop.com/sectigo-code-signing-certificates
- [S10] CodeSignCert deals (reseller page): token with international shipping $130 — https://codesigncert.com/code-signing-certificate-deals
- [S11] Sectigo official FAQ, OV validation for orgs and individuals (vendor page): individuals eligible; legal name or registered DBA in cert — https://www.sectigo.com/faqs/detail/OV-Code-Signing-Validation-for-Organizations-and-Individuals
- [S12] SSL.com IV code signing (vendor page): $129/yr 1y, $116.10 2y, $109.65 3y; +$379 token; personal-name publisher; no business registration — https://www.ssl.com/products/software-integrity/code-signing/iv/
- [S13] Mercury WINDOWS-SIGNING (community proof): SimplySign + jsign headless on Linux + GHA workflow example — https://github.com/rhizomatica/mercury/blob/HEAD/docs/WINDOWS-SIGNING.md
- [S14] SafeSign (community tool): Certum SimplySign cloud signing CLI with TOTP secret, no desktop app — https://github.com/glennawatson/safesign
- [S15] SSL.com GitHub Action for CodeSigner (vendor org repo) — https://github.com/SSLcom/actions-codesigner
- [S16] SSL.com OV code signing (vendor page): same $129/$116.10/$109.65 pricing as IV — https://www.ssl.com/products/software-integrity/code-signing/ov/
- [S17] CheapSSLSecurity DigiCert (reseller page): OV $438 1y (~$406/yr 3y), EV $598 1y; claims individuals eligible — https://cheapsslsecurity.com/digicert/code-signing-certificate.html
- [S18] DigiCert code signing datasheet PDF (vendor doc, date unknown): 1y $499 OV / $699 EV — https://www.digiCert.com/content/dam/digicert/pdfs/digicert-code-signing-instilling-trust-in-your-users-datasheet-en.pdf
- [S19] sortOfRemoteNG EV decision doc (community): DigiCert intl token shipping ~$50 — https://github.com/supermarsx/sortOfRemoteNG/blob/HEAD/docs/release/windows-ev-cert.md
- [S20] WHTop DigiCert comparison (third-party): KeyLocker $65/mo incl. 1000 ops/yr — https://www.whtop.com/compare/digicert,globalsign
- [S21] GMO/GlobalSign press release 2010 (vendor, old): code signing for individual developers — https://group.gmo/en/news/article/422/
- [S22] TBS Certificates GlobalSign prices (reseller page): OV £252/yr, EV £316/yr — https://globalsign.tbs-certificates.co.uk/tarifs_globalsign.html.en
- [S23] TutHost GlobalSign (reseller page): OV $450/yr, EV $550/yr — https://tuthost.ua/en/ssl/code-signing/
- [S24] GlobalSign code signing page (vendor page): lists $529 price — https://www.globalsign.com/en/code-signing-certificate
- [S25] SSLDragon CSR guide (third-party): hardware-key rule since 2023-06-01, FIPS 140-2 L2 / CC EAL4+ — https://www.ssldragon.com/how-to/generate-csr/code-signing-certificate/
- [S26] SSLDragon code signing tutorials (third-party): CSC-31, 460-day cap from 2026-03-01, was 39 months — https://www.ssldragon.com/how-to/code-signing/
- [S27] DigiCert docs (vendor page): code signing orders 365–459-day validity — https://docs.digicert.com/en/certcentral/manage-account/certcentral-subscriptions/how-digicert-subscriptions-affect-certcentral-services-api-integrations.html
- [S28] Spyboy blog (third-party): timestamping keeps signed files valid; 460-day rule summary — https://spyboy.blog/2026/10/06/windows-protected-your-pc-why-your-app-gets-blocked-and-how-code-signing-fixes-it/
- [S29] CodeSignCert EV page (reseller page): timestamped software stays trusted; reputation doesn't auto-transfer — https://codesigncert.com/ca/ev-code-signing-certificates
- [S30] SSLDragon EXE signing guide (third-party): cert + hash reputation signals; EV no longer bypasses — https://www.ssldragon.com/how-to/code-signing/sign-exe/
- [S31] Microsoft Learn, code signing options (authority page): EV same as OV since 2024, no instant bypass — https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options
- [S32] ToDesktop blog (third-party): reputation mechanics, hash resets per build — https://www.todesktop.com/blog/posts/windows-apps-psa-ev-certs-do-not-grant-immediate-reputation-anymore
- [S33] ITProExpert guide (third-party): reputation on thumbprint; renewal resets; no MS transfer process — https://itproexpert.com/how-to-code-sign-fastssl-sectigo-digicert-using-yubikey-5c-nfc-fips-v5-4-hsm/
- [S34] Advanced Installer guide (third-party): renewal doesn't carry reputation; re-sign trick — https://www.advancedinstaller.com/prevent-smartscreen-from-appearing.html
- [S35] DuDuClaw desktop-unblock doc (community, 2026-06): Certum Autopay Visa/Mastercard-only — https://github.com/zhixuli0406/duduclaw/blob/HEAD/docs/guides/desktop-unblock.md
