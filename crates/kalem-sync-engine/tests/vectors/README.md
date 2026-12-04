# Test vectors

Fixed inputs and expected outputs for the client-side parts of the contract: login folding, the key schedule, IDs, the recovery key, the envelope, and the multipart hash (CONTRACT §11, items 1–11). The Rust engine checks them natively and on wasm32. The Worker checks the ones it computes too (fold, skeleton, the multipart hash). Every input and output is written out, so a reader never needs the TypeScript.

Contract version: **0.15** (2026-12-01). Each file says so in its `contract` field.

## How they're made

- `gen/` is a second, independent implementation of the client-side derivations and the envelope, written from CONTRACT.md with `@noble/hashes` 2.0.1 and `@noble/ciphers` 2.1.1. Folding comes from `contract/unicode/fold.ts`, and base32 from `contract/bytes.ts`. It sees only the fixed test keys below.
- It is PLAN §2's scoped exception: nothing in `fake/` or `src/` may import it, and `test/vectors.test.ts` fails if anything does. It moves to kalem with the contract.
- `bun run vectors` writes every `*.json` here. Running it twice gives the same bytes: the inputs are fixed, and nothing is random.
- `bun run test` rebuilds every file in memory and compares it byte for byte with the committed one. So after changing `gen/`, run `bun run vectors` and commit the result in the same commit. A contract change bumps `contract` in `gen/fixtures.ts` as well.
- The deflated payloads come from `gen/deflate.ts`, a small encoder (fixed Huffman codes, greedy matching) that gives the same bytes on every runtime. Zlib builds don't: Node's and Bun's differ.

## Conventions in every file

- Each file is `{"about", "contract", "cases": [...]}`.
- **Bytes** are lowercase hex strings. `""` is zero bytes.
- **Text** is a JSON string, and the file is ASCII: every character above U+007E is a `\u` escape (astral characters as surrogate pairs). So a test string survives any editor exactly, NFD included. Parse the files with a JSON parser; don't search them as text.
- **Code points** are listed beside the text that matters, as `"U+00DF"`, so the intent is visible without decoding escapes.
- **Byte specs** stand in for long byte strings. A spec is one of:
  - `{"hex": "…"}`: these exact bytes;
  - `{"mod251": n}`: n bytes where byte i is `i mod 251`, for i from 0 (BLAKE3's own test-vector input);
  - `{"concat": [spec, …]}`: the specs one after another.
- **Lengths** are in bytes unless a field says code points.
- **Purpose, scope, and key strings** are text and enter the AAD as their UTF-8 bytes. An `rpid` or account ID scope is its 26-character base32 text, not the 16 raw bytes.

## The fixed inputs

Each random-looking value is BLAKE3 of a label (`gen/fixtures.ts`), so it never changes and hides no byte-order bug the way an all-zero key would. The files spell every value out, so you never need the labels.

| Name | Bytes | Where it shows |
|---|---|---|
| `master` | 32 | derive.json input for `authKey` and `unlockKey` |
| `R` | 16 | derive.json, recovery.json |
| `PK` | 32 | derive.json input for the three content keys |
| account key (AK) | 32 | the `ak` of every wrap's meta; the key of `project` and `device` seals |
| `serverSalt` | 16 | salt.json, argon2id.json |
| nonce prefix | 19 | every seal |
| `rpid`, account ID, hosted device ID | 16 each, as 26 base32 characters | seal scopes and key strings |
| engine device ID | 5, as 8 base32 characters | stamps, `h/` keys, own-storage device labels |
| login | the username `Pena Biru` | salt.json, argon2id.json, wrap scopes (`pena biru`) |

## fold.json

CONTRACT §3.1 `fold(s)`, pinned to Unicode 15.1. 40 cases.

| Field | Meaning |
|---|---|
| `name` | what the case shows |
| `input`, `inputCodePoints` | the text as typed |
| `result` | `"ok"`, or `"login_invalid"` when fold refuses it |
| `fold`, `foldCodePoints` | the folded text; null when refused |
| `foldUtf8` | its UTF-8 bytes, the input of `login_key`'s HMAC; null when refused |
| `username` | `"ok"` or `"login_invalid"` for the same text as a username, which also may not be 16 ASCII digits once U+0020 and U+002D are removed (`foldLogin`) |

Check: `fold(input)` equals `fold`, or refuses when `fold` is null. A case with `result: "ok"` and `username: "login_invalid"` is an account number, or text that folds to one.

## skeleton.json

CONTRACT §3.1 `login_skel`: the UTS #39 skeleton of the folded login, with Unicode 15.1 `confusables.txt` (`skel_v = 1`).

| Field | Meaning |
|---|---|
| `a`, `aCodePoints`; `b`, `bCodePoints` | two logins as typed |
| `foldA`, `foldB` | their folds |
| `skeletonA`, `skeletonACodePoints`; `skeletonB`, `skeletonBCodePoints` | `skeleton(fold(…))` |
| `collide` | true when the skeletons are equal, so the second sign-up gets `409 login_taken` |

## salt.json

CONTRACT §8.1 `salt = derive("kalem-sync/v1 salt", utf8(fold(login)) ‖ 0x00 ‖ serverSalt)[0..16]`.

| Field | Meaning |
|---|---|
| `own` | true for own storage |
| `login`, `loginCodePoints` | the login as typed; null for own storage |
| `fold` | `fold(login)`; for own storage, the empty string |
| `serverSalt` | 16 bytes |
| `input` | the exact bytes `derive` reads |
| `salt` | 16 bytes |

**Own storage** uses the empty string itself, not `fold("")`: fold refuses anything under 3 code points. So its input is `0x00 ‖ serverSalt`, 17 bytes.

## argon2id.json

CONTRACT §8.1 `master = Argon2id(utf8(NFC(password)), salt, m, t, p, version 0x13, 32 bytes, no secret, no AD)`.

| Field | Meaning |
|---|---|
| `passwordText`, `passwordCodePoints` | the password as typed; null for the RFC case |
| `password` | the exact bytes Argon2id reads: `utf8(NFC(passwordText))`, never trimmed |
| `login`, `own`, `serverSalt` | where the salt comes from (as in salt.json); null for the RFC case |
| `salt` | 16 bytes |
| `secret`, `ad` | Argon2's secret K and associated data X; `""` means none |
| `m` (KiB), `t`, `p`, `version` (19 = 0x13), `tagLength` | the parameters |
| `tag` | the output: `master` for our cases |
| `authKey`, `unlockKey` | `derive` of that master (§8.1); null for the RFC case |

- **The first case is RFC 9106 §5.3** (Argon2id, m = 32, t = 3, p = 4, with a secret and AD). Its expected tag is `0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659`. Kalem never uses a secret or AD; the case is there to prove the library. `@noble/hashes` calls them `key` and `personalization`; check the Rust `argon2` crate's API for its names (0.5 had `Argon2::new_with_secret` and `ParamsBuilder::data`).
- **The next cases use our settings:** m = 65,536 KiB (64 MiB), t = 3, p = 4. The NFD case gives the NFC case's bytes and master. Two cases pin NFC-as-of-15.1: a password with U+0897 + U+0316 (a newer runtime would reorder them) and one with U+105D2 + U+0307 (a newer runtime would compose them); their `password` bytes show the pinned result. Each takes about 2 s in pure JavaScript.
- **The `type: "params"` cases are parameter verdicts** at the floor and the ceiling (CONTRACT §3.2), not Argon2 runs: a client refuses the invalid ones without attempting them, and never pins them. Each varies one setting off the floor.

| Field (`params`) | Meaning |
|---|---|
| `m` (KiB), `t`, `p` | the settings to judge |
| `saltLen` | the salt's length in bytes (16 is the only valid one) |
| `result` | `"valid"` or `"invalid"` |
| `reason` | why invalid, in the client's classes: `"too_weak"` below the floor (`m < 65536`, `t < 3`, `p != 4`), `"invalid"` above the ceiling (`m > 262144`, `t > 10`) or a salt that is not 16 bytes; null when valid |

## derive.json

Every `derive` row of CONTRACT §8.1. `derive(ctx, input)` is BLAKE3's `derive_key` mode with the context string, 32 bytes out.

| Field | Meaning |
|---|---|
| `value` | the row: `salt`, `authKey`, `unlockKey`, `recoveryAuth`, `recoveryUnseal`, `contentKey`, `nameKey`, `blobKey`, `identKey` |
| `ctx` | the context string (ASCII) |
| `inputName` | which fixed input it is: `master`, `R`, `PK`, or the salt's byte string |
| `input` | its bytes |
| `derive` | the full 32-byte output |
| `length`, `output` | the value: the first `length` bytes (16 for the salt, 32 otherwise) |

## recovery.json

CONTRACT §8.1, the recovery key. Cases have `type` `"encode"` or `"decode"`.

**Encoding.** Take R (16 bytes) as a 128-bit big-endian number. Write it as 26 Crockford base32 characters, most significant first: 130 bits, so the first 2 bits are zero and the first character is 0–7. The alphabet is `0123456789ABCDEFGHJKMNPQRSTVWXYZ`. Add 2 check characters: the first 10 bits of `BLAKE3(R)` (the default 32-byte hash of the 16 raw bytes), that is `h[0] << 2 | h[1] >> 6`, high 5 bits first. Show the 28 characters uppercase in 7 groups of 4 joined by `-`.

| Field (`encode`) | Meaning |
|---|---|
| `r` | R, 16 bytes |
| `blake3` | BLAKE3(R), for debugging |
| `check` | the 10-bit check, 0–1023 |
| `display` | the key as shown |

**Decoding,** in this order; the first failure is the error:

1. Remove every U+0020 and U+002D. Nothing else is removed: a tab is an error.
2. Uppercase ASCII `a`–`z` only. (A Unicode uppercase would turn `ı` into `I`.)
3. Read `I` and `L` as `1`, and `O` as `0`.
4. Every character must be in the alphabet: else `"char"`.
5. There must be 28: else `"length"`.
6. The first must be at most 7, so R fits 128 bits: else `"first_char"`.
7. The last 2 must equal the check of the R the first 26 give: else `"check"`.

| Field (`decode`) | Meaning |
|---|---|
| `input` | the text as typed |
| `result` | `"ok"` or `"error"` |
| `r` | R when ok, else null |
| `error` | `"char"`, `"length"`, `"first_char"`, or `"check"`; null when ok |

## ids.json

CONTRACT §8.2 and §2. Cases have a `type`.

| `type` | Fields | Meaning |
|---|---|---|
| `foldPath` | `path`, `pathCodePoints`, `foldPath`, `foldPathCodePoints`, `foldPathUtf8` | NFC, then simple case folding (statuses C and S), Unicode 15.1 |
| `oid` | `nameKey`, `path`, `foldPath`, `oid` | `base32lower(BLAKE3_keyed(nameKey, utf8(foldPath(path)))[0..16])`, 26 characters |
| `iid` | `identKey`, `ident`, `iid` | `base32lower(BLAKE3_keyed(identKey, utf8(ident))[0..16])`, 26 characters, no folding |
| `bid` | `blobKey`, `content` (a byte spec), `bid` | `base32lower(BLAKE3_keyed(blobKey, content)[0..16])` |
| `id` | `bytes`, `id` | 16 bytes as 26 lowercase RFC 4648 base32 characters, no padding |
| `idDecode` | `text`, `result` (`"ok"` or `"invalid"`), `bytes` (null when invalid) | the one spelling rule |

- `base32lower` is RFC 4648 base32, lowercase, without padding. 16 bytes are 26 characters, and the last carries 2 zero bits, so it is one of `a e i m q u y 4`.
- **A reader refuses any other spelling:** uppercase, padding, the wrong length, nonzero spare bits, or a character outside `a`–`z` and `2`–`7`.
- The `oid` cases repeat the `foldPath` cases' paths with the nameKey from derive.json. Case-only pairs and NFC/NFD pairs share an oid; `Straße.md` and `STRASSE.md` don't.
- `ABC` ≠ `abc`; `k7f3q2xd` as an ident and as a path give different keys.

## seal.json

CONTRACT §8.3 envelopes, one or more per purpose. All use the same fixed nonce prefix.

| Field | Meaning |
|---|---|
| `id`, `name` | the case (open-fail.json refers to `id`) |
| `purpose`, `scope`, `keyString` | the AAD's context, as text |
| `scopeUtf8` | the scope's bytes, since a scope can be 256 bytes (`wrap-pw-long-scope`) |
| `keyName`, `key` | which key from the §8.3 table, and its 32 bytes |
| `prefix` | the 19-byte nonce prefix |
| `header` | the 25 header bytes |
| `aad` | the full AAD |
| `meta` | the exact meta bytes sealed (UTF-8 JSON; JSON isn't canonical, so the bytes are what counts) |
| `metaText` | the same, as text, for reading |
| `payload` | a byte spec: the exact payload sealed |
| `content` | a byte spec when the payload is raw deflate: what it inflates to; else null |
| `payloadLength`, `pLength`, `chunks` | sizes: P is `u32be(len(meta)) ‖ meta ‖ payload` |
| `objectLength`, `objectSha256` | the sealed object |
| `object` | the sealed object in hex when it is under 70,000 bytes; else null |

**Checking a case:**

1. Build the header and AAD from the fields and compare with `header` and `aad`.
2. Seal: P = `u32be(len(meta)) ‖ meta ‖ payload`, in 65,536-byte chunks with the last 1–65,536 bytes; chunk i's nonce is `prefix ‖ u32be(i) ‖ u8(last ? 1 : 0)`. The result must equal `object`, or have `objectLength` and `objectSha256`.
3. Open the object with `key` and the context. You get `meta` and `payload` back.
4. If `content` is set, raw-inflate (RFC 1951, no zlib header) the payload and compare with `content`. Deflate output isn't canonical across libraries, so a sealer seals the given payload as it is, and never re-deflates `content` to compare.

**Meta conventions in these vectors.** The meta fields follow §8.4. Binary values inside meta (`blake3`, `pk`, `ak`) are base64url without padding, as §2 says for JSON. A `stamp` is `[counter, device]` with the engine's 8-character device ID. The `hist` meta names its parent as the integer 41 (counter 42's previous), and the `project` meta spells its `projectId` in the written form. Every `file` and `tomb` meta carries `ident` (a node id, or null at an `oid` key) and `rule: 1`. Each manifest entry carries its key's `kid`, an `iid` here; one entry is a renamed scene, the same `kid` under its new path with its old path in `removed`. Unknown meta fields are ignored, so a reader must not depend on field order.

**Coverage.** Every purpose: `file` (inline, 1 byte, deflate on, a tombstone, a blob pointer), `blob` (200,000 bytes in 4 chunks; P of 65,535, 65,536, and 65,537 bytes), `hist` (deflate on), `lock`, `project`, `device` (hosted and own), `wrap-pw` and `wrap-rec` (a login scope and `own`), and a 256-byte scope whose length is `01 00`; plus nesting at depth 32, which opens, and an integer at 2^53 − 1.

## open-fail.json

Objects a reader must refuse: every case of CONTRACT §11 item 9, plus the rest of §8.3's reader rules. A case is either an edit of a seal.json object or a fresh seal of a bad plaintext.

| Field | Meaning |
|---|---|
| `id`, `name` | the case |
| `base`, `mutations` | the seal.json `id` to start from, and the edits to apply in order; `base` is null for a fresh seal |
| `p` | a byte spec when `base` is null: seal this P as it is (with `key`, `prefix`, and the context below) |
| `keyName`, `key`, `purpose`, `scope`, `keyString` | what the reader opens with (they differ from the base in the `wrong-…` cases) |
| `prefix` | the nonce prefix |
| `objectLength`, `objectSha256` | the bytes the reader is given, so you can check your edits |
| `object` | those bytes in hex when they are at most 4,096 bytes; else null |
| `reason`, `chunk` | the expected refusal, and for `tag` the failing chunk's index (else null) |

**Mutations** (offsets count from the object's first byte):

| `op` | Fields | Does |
|---|---|---|
| `flip` | `offset`, `bit` | `object[offset] ^= 1 << bit` |
| `set` | `offset`, `hex` | overwrites bytes from `offset` |
| `truncate` | `length` | keeps the first `length` bytes |
| `append` | `hex` | adds bytes at the end |
| `swap` | `a`, `b`, `length` | swaps `object[a..a+length]` and `object[b..b+length]` (`a + length ≤ b`) |
| `reseal` | `chunk`, `last` | replaces sealed chunk `chunk` (at byte 25 + 65,552 × chunk) by the base's plaintext chunk sealed again with the base's key and AAD, under the nonce `prefix ‖ u32be(chunk) ‖ u8(last)` |

**The reference reader** checks in this order and stops at the first failure:

1. Fewer than 25 bytes: `truncated`. Magic not `KSY1`: `magic`. Version not 1: `version`. `chunk_log2` not 16: `chunk_log2`.
2. The chunk layout from the length alone: full sealed chunks of 65,552 bytes, then a final one of 17 to 65,552 bytes. Nothing after the header, or a final piece under 17 bytes: `truncated`. More than 2^32 chunks: `too_many_chunks` (no vector; it would need 280 TB).
3. Each chunk in order, flagged last exactly when it is the final one in the bytes. A tag failure is `tag`, with the chunk's index. This one rule catches a truncated stream, an extra chunk, swapped chunks, and a last flag on a middle chunk: in each, some chunk's position disagrees with the flag or index it was sealed with.
4. P shorter than 4 bytes, or a meta length over 65,536 or past the end of P: `meta_length`.
5. Meta is strict I-JSON holding an object, else `meta_json`: a leading `EF BB BF`, bad UTF-8 or JSON, a top level that isn't an object, a duplicate key (keys compare decoded), a lone surrogate escape, a number outside the double range (`1e400` reads as infinity), or an object or array at depth 33 or deeper (the top-level object is depth 1; scalars don't count). `meta.v` is the token `1` exactly, else `meta_v`: `1.0`, `1e0`, and `1.000…055` read as 1 but are refused, as are `-0` and `9007199254740992`. (`01` never reaches the `v` check: it isn't JSON.)

The Rust engine should give the same reason. A reader built differently may name a structural failure differently, but it must refuse every case.

## multipart.json

CONTRACT §4.2 and §4.4, an object's `hash`. One part: the plain SHA-256 of the bytes. Two or more parts: the SHA-256 of the parts' raw 32-byte SHA-256 digests, concatenated in order.

| Field | Meaning |
|---|---|
| `contractPartSize` | true when `partSize` is the contract's 16,777,216; false for a small, illustrative part size |
| `partSize`, `size`, `parts` | parts are `partSize` bytes, the last 1 to `partSize`; `parts` = `ceil(size / partSize)`, or 1 for an object sent whole by PUT |
| `content` | `{"mod251": size}`: the pattern runs over the whole object, so part k starts at byte `k × partSize` of it |
| `partSha256` | each part's SHA-256 (for one part, the object's) |
| `hash` | the object's `hash` |

The 13-part case at the contract part size is 201,327,592 bytes, over the paid `objectMax` (200,114,413). The hash rule doesn't care, and 13 parts can't fit under that limit.

## third_party/xchacha20_poly1305_test.json

Project Wycheproof's XChaCha20-Poly1305 vectors, unchanged (CONTRACT §11 item 10).

- **Source:** https://raw.githubusercontent.com/C2SP/wycheproof/main/testvectors_v1/xchacha20_poly1305_test.json, downloaded 2026-10-30. The newest commit touching the file then was `e0df04e0c033f2d25c5051dd06230336c7822358` (2025-10-07).
- **SHA-256:** `a79de072571b90eb40c3a63ce0c7f75dcb4b62323c8870228e1f61dcc61d63a9`; `test/vectors.test.ts` checks it.
- **Licence:** Apache License 2.0 (https://github.com/C2SP/wycheproof/blob/main/LICENSE).
- **Contents:** 315 tests: 306 with a 24-byte nonce (valid and invalid), and 9 with other nonce lengths, all invalid.
- `test/vectors.test.ts` runs every test against `@noble/ciphers`' `xchacha20poly1305`, so the library behind every vector here is checked too. The Rust engine runs the same file against the `chacha20poly1305` crate.
