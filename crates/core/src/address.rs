use bs58::Alphabet;

use crate::derivation::Key;
use crate::error::{Error, Result};
use crate::hash::{dsha256, hash160, keccak256};
use crate::Chain;

pub fn encode(chain: Chain, key: &Key) -> Result<String> {
    Ok(match (chain, key) {
        (Chain::Bitcoin, Key::Secp(k)) => segwit_v0("bc", &k.public_compressed())?,
        (Chain::Litecoin, Key::Secp(k)) => segwit_v0("ltc", &k.public_compressed())?,
        (Chain::BitcoinCash, Key::Secp(k)) => bitcoin_cash(&k.public_compressed()),
        (Chain::Dogecoin, Key::Secp(k)) => p2pkh(0x1e, &k.public_compressed()),
        (Chain::Ethereum, Key::Secp(k)) => ethereum(&k.public_uncompressed()),
        (Chain::Tron, Key::Secp(k)) => tron(&k.public_uncompressed()),
        (Chain::Xrp, Key::Secp(k)) => xrp(&k.public_compressed()),
        (Chain::Solana, Key::Ed(k)) => solana(&k.public()),
        (Chain::Stellar, Key::Ed(k)) => stellar(&k.public()),
        (Chain::Sui, Key::Ed(k)) => sui(&k.public()),
        (Chain::Aptos, Key::Ed(k)) => aptos(&k.public()),
        (Chain::Near, Key::Ed(k)) => near(&k.public()),
        (Chain::Ton, Key::Ed(k)) => ton(&k.public(), false, false),
        _ => return Err(Error::Crypto(format!("{chain:?} key is on the wrong curve"))),
    })
}

pub fn ethereum(pubkey: &[u8; 65]) -> String {
    eip55(&keccak256(&pubkey[1..])[12..].try_into().unwrap())
}

pub fn eip55(addr: &[u8; 20]) -> String {
    let lower = hex::encode(addr);
    let hash = keccak256(lower.as_bytes());
    let mixed: String = lower
        .char_indices()
        .map(|(i, c)| match hash[i / 2] >> (4 * (1 - i % 2)) & 8 {
            0 => c,
            _ => c.to_ascii_uppercase(),
        })
        .collect();
    format!("0x{mixed}")
}

pub fn parse_ethereum(s: &str) -> Result<[u8; 20]> {
    let bad = |why: &str| Error::InvalidAddress(format!("{why}: {s}"));
    let digits = s.strip_prefix("0x").ok_or_else(|| bad("missing 0x"))?;
    let addr: [u8; 20] =
        hex::decode(digits).ok().and_then(|b| b.try_into().ok()).ok_or_else(|| bad("not 20 bytes of hex"))?;
    let mixed = digits.bytes().any(|b| b.is_ascii_uppercase()) && digits.bytes().any(|b| b.is_ascii_lowercase());
    if mixed && eip55(&addr) != s {
        return Err(bad("EIP-55 checksum mismatch"));
    }
    Ok(addr)
}

pub fn tron(pubkey: &[u8; 65]) -> String {
    base58check(&[&[0x41], &keccak256(&pubkey[1..])[12..]].concat(), Alphabet::BITCOIN)
}

pub fn p2pkh(version: u8, pubkey: &[u8; 33]) -> String {
    base58check(&[&[version][..], &hash160(pubkey)].concat(), Alphabet::BITCOIN)
}

pub fn p2sh_p2wpkh(version: u8, pubkey: &[u8; 33]) -> String {
    let redeem = [&[0x00, 0x14][..], &hash160(pubkey)].concat();
    base58check(&[&[version][..], &hash160(&redeem)].concat(), Alphabet::BITCOIN)
}

pub fn xrp(pubkey: &[u8; 33]) -> String {
    base58check(&[&[0][..], &hash160(pubkey)].concat(), Alphabet::RIPPLE)
}

pub fn segwit_v0(hrp: &str, pubkey: &[u8; 33]) -> Result<String> {
    let hrp = bech32::Hrp::parse(hrp).map_err(|e| Error::InvalidAddress(e.to_string()))?;
    bech32::segwit::encode_v0(hrp, &hash160(pubkey)).map_err(|e| Error::InvalidAddress(e.to_string()))
}

pub fn taproot(hrp: &str, output_x: &[u8; 32]) -> Result<String> {
    let hrp = bech32::Hrp::parse(hrp).map_err(|e| Error::InvalidAddress(e.to_string()))?;
    bech32::segwit::encode_v1(hrp, output_x).map_err(|e| Error::InvalidAddress(e.to_string()))
}

pub fn bitcoin_script(script: &[u8]) -> Option<String> {
    let bc = bech32::Hrp::parse("bc").ok()?;
    match script {
        [0x00, 0x14, h @ ..] | [0x00, 0x20, h @ ..] if h.len() == script[1] as usize => {
            bech32::segwit::encode_v0(bc, h).ok()
        }
        [0x51, 0x20, x @ ..] if x.len() == 32 => bech32::segwit::encode_v1(bc, x).ok(),
        [0x76, 0xa9, 0x14, h @ .., 0x88, 0xac] if h.len() == 20 => {
            Some(base58check(&[&[0x00][..], h].concat(), Alphabet::BITCOIN))
        }
        [0xa9, 0x14, h @ .., 0x87] if h.len() == 20 => Some(base58check(&[&[0x05][..], h].concat(), Alphabet::BITCOIN)),
        _ => None,
    }
}

pub fn bitcoin_cash(pubkey: &[u8; 33]) -> String {
    cashaddr("bitcoincash", 0, &hash160(pubkey)).expect("20-byte hash is a valid cashaddr size")
}

pub fn cashaddr(prefix: &str, kind: u8, hash: &[u8]) -> Result<String> {
    const SIZES: [usize; 8] = [20, 24, 28, 32, 40, 48, 56, 64];
    let size = SIZES
        .iter()
        .position(|n| *n == hash.len())
        .ok_or_else(|| Error::InvalidAddress(format!("cashaddr hash of {} bytes", hash.len())))?;
    let payload = regroup(&[&[(kind & 0x0f) << 3 | size as u8][..], hash].concat(), 5);
    let checksum_input: Vec<u8> =
        prefix.bytes().map(|b| b & 0x1f).chain([0]).chain(payload.iter().copied()).chain([0; 8]).collect();
    let poly = cashaddr_polymod(&checksum_input) ^ 1;
    let checksum = (0..8).map(|i| (poly >> (5 * (7 - i)) & 0x1f) as u8);
    let body: String = payload
        .iter()
        .copied()
        .chain(checksum)
        .map(|v| b"qpzry9x8gf2tvdw0s3jn54khce6mua7l"[v as usize] as char)
        .collect();
    Ok(format!("{prefix}:{body}"))
}

pub fn decode_cashaddr(addr: &str, prefix: &str) -> Result<(u8, Vec<u8>)> {
    let bad = |why: &str| Error::InvalidAddress(format!("{why}: {addr}"));
    if addr.bytes().any(|b| b.is_ascii_lowercase()) && addr.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(bad("mixed case"));
    }
    let lower = addr.to_ascii_lowercase();
    let body = match lower.split_once(':') {
        Some((p, b)) if p == prefix => b,
        Some(_) => return Err(bad("wrong network prefix")),
        None => &lower,
    };
    let values = body
        .bytes()
        .map(|c| b"qpzry9x8gf2tvdw0s3jn54khce6mua7l".iter().position(|x| *x == c).map(|v| v as u8))
        .collect::<Option<Vec<u8>>>()
        .ok_or_else(|| bad("invalid character"))?;
    let checked: Vec<u8> = prefix.bytes().map(|b| b & 0x1f).chain([0]).chain(values.iter().copied()).collect();
    if values.len() < 9 || cashaddr_polymod(&checked) != 1 {
        return Err(bad("bad checksum"));
    }
    let data = values[..values.len() - 8].to_vec();
    let bytes = ungroup(&data, 5).ok_or_else(|| bad("bad padding"))?;
    let (version, hash) = bytes.split_first().ok_or_else(|| bad("empty payload"))?;
    if version & 0x80 != 0 || cashaddr(prefix, version >> 3, hash).ok().as_deref() != Some(&format!("{prefix}:{body}"))
    {
        return Err(bad("inconsistent version byte"));
    }
    Ok((version >> 3, hash.to_vec()))
}

pub fn decode_base58check(addr: &str) -> Result<Vec<u8>> {
    let bad = || Error::InvalidAddress(format!("bad base58check: {addr}"));
    let raw = bs58::decode(addr).into_vec().map_err(|_| bad())?;
    let (payload, check) = raw.split_at(raw.len().checked_sub(4).ok_or_else(bad)?);
    match dsha256(payload)[..4] == *check {
        true => Ok(payload.to_vec()),
        false => Err(bad()),
    }
}

pub(crate) fn ungroup(data: &[u8], bits: u32) -> Option<Vec<u8>> {
    let (mut acc, mut n, mut out) = (0u32, 0u32, vec![]);
    for v in data {
        acc = (acc << bits | u32::from(*v)) & 0xfff;
        n += bits;
        if n >= 8 {
            n -= 8;
            out.push((acc >> n) as u8);
        }
    }
    (n < bits && acc & ((1 << n) - 1) == 0).then_some(out)
}

fn cashaddr_polymod(values: &[u8]) -> u64 {
    const GEN: [u64; 5] = [0x98f2bc8e61, 0x79b76d99e2, 0xf33e5fb3c4, 0xae2eabe2a8, 0x1e4f43e470];
    values.iter().fold(1u64, |chk, v| {
        let top = chk >> 35;
        let chk = (chk & 0x07_ffff_ffff) << 5 ^ u64::from(*v);
        GEN.iter().enumerate().filter(|(i, _)| top >> i & 1 == 1).fold(chk, |c, (_, g)| c ^ g)
    })
}

pub fn solana(pubkey: &[u8; 32]) -> String {
    bs58::encode(pubkey).into_string()
}

pub fn stellar(pubkey: &[u8; 32]) -> String {
    let payload = [&[6 << 3][..], pubkey].concat();
    let crc = crc16_xmodem(&payload).to_le_bytes();
    alphabet(&[payload, crc.to_vec()].concat(), 5, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567")
}

pub fn sui(pubkey: &[u8; 32]) -> String {
    use blake2::digest::{consts::U32, Digest};
    format!("0x{}", hex::encode(blake2::Blake2b::<U32>::new().chain_update([0]).chain_update(pubkey).finalize()))
}

pub fn aptos(pubkey: &[u8; 32]) -> String {
    use sha3::{Digest, Sha3_256};
    format!("0x{}", hex::encode(Sha3_256::new().chain_update(pubkey).chain_update([0]).finalize()))
}

pub fn near(pubkey: &[u8; 32]) -> String {
    hex::encode(pubkey)
}

pub fn ton(pubkey: &[u8; 32], bounceable: bool, testnet: bool) -> String {
    let tag = 0x11 | (!bounceable as u8) << 6 | (testnet as u8) << 7;
    let raw = [&[tag, 0][..], &crate::signing::ton::account_id(pubkey)].concat();
    let crc = crc16_xmodem(&raw).to_be_bytes();
    alphabet(&[raw, crc.to_vec()].concat(), 6, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_")
}

pub fn ton_raw(pubkey: &[u8; 32]) -> String {
    format!("0:{}", hex::encode(crate::signing::ton::account_id(pubkey)))
}

pub fn decode_stellar(addr: &str) -> Result<[u8; 32]> {
    let bad = || Error::InvalidAddress(format!("not a Stellar account: {addr}"));
    let values = addr
        .bytes()
        .map(|c| b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567".iter().position(|x| *x == c).map(|v| v as u8))
        .collect::<Option<Vec<u8>>>()
        .filter(|v| v.len() == 56)
        .ok_or_else(bad)?;
    let raw = ungroup(&values, 5).ok_or_else(bad)?;
    match (raw[0], crc16_xmodem(&raw[..33]).to_le_bytes() == raw[33..]) {
        (0x30, true) => Ok(raw[1..33].try_into().unwrap()),
        _ => Err(bad()),
    }
}

pub fn decode_xrp(addr: &str) -> Result<[u8; 20]> {
    let bad = || Error::InvalidAddress(format!("not an XRP classic address: {addr}"));
    let raw = bs58::decode(addr).with_alphabet(Alphabet::RIPPLE).into_vec().map_err(|_| bad())?;
    match raw.len() == 25 && raw[0] == 0 && dsha256(&raw[..21])[..4] == raw[21..] {
        true => Ok(raw[1..21].try_into().unwrap()),
        false => Err(bad()),
    }
}

const X_MAIN: [u8; 2] = [0x05, 0x44];
const X_TEST: [u8; 2] = [0x04, 0x93];

pub fn decode_x_address(addr: &str) -> Result<([u8; 20], Option<u32>)> {
    let bad = |why: &str| Error::InvalidAddress(format!("{why}: {addr}"));
    let raw = bs58::decode(addr).with_alphabet(Alphabet::RIPPLE).into_vec().map_err(|_| bad("not base58"))?;
    if raw.len() != 35 || dsha256(&raw[..31])[..4] != raw[31..] {
        return Err(bad("not an X-address"));
    }
    match [raw[0], raw[1]] {
        X_MAIN => {}
        X_TEST => return Err(bad("testnet X-address")),
        _ => return Err(bad("unknown X-address prefix")),
    }
    let tag = u64::from_le_bytes(raw[23..31].try_into().unwrap());
    let account = raw[2..22].try_into().unwrap();
    match (raw[22], tag) {
        (0, 0) => Ok((account, None)),
        (1, t) if t <= u64::from(u32::MAX) => Ok((account, Some(t as u32))),
        _ => Err(bad("invalid X-address tag")),
    }
}

pub fn x_address(account: &[u8; 20], tag: Option<u32>) -> String {
    let mut payload = [&X_MAIN[..], account, &[tag.is_some() as u8]].concat();
    payload.extend(u64::from(tag.unwrap_or(0)).to_le_bytes());
    base58check(&payload, Alphabet::RIPPLE)
}

pub fn xrp_classic(account: &[u8; 20]) -> String {
    base58check(&[&[0][..], account].concat(), Alphabet::RIPPLE)
}

pub fn decode_tron(addr: &str) -> Result<[u8; 21]> {
    let payload = decode_base58check(addr)?;
    match payload.first() {
        Some(0x41) if payload.len() == 21 => Ok(payload.try_into().unwrap()),
        _ => Err(Error::InvalidAddress(format!("not a Tron address: {addr}"))),
    }
}

fn base58check(payload: &[u8], alphabet: &Alphabet) -> String {
    bs58::encode([payload, &dsha256(payload)[..4]].concat()).with_alphabet(alphabet).into_string()
}

pub(crate) fn crc16_xmodem(data: &[u8]) -> u16 {
    data.iter().fold(0u16, |crc, b| {
        (0..8).fold(crc ^ u16::from(*b) << 8, |c, _| if c & 0x8000 != 0 { c << 1 ^ 0x1021 } else { c << 1 })
    })
}

fn regroup(data: &[u8], bits: u32) -> Vec<u8> {
    let mask = (1u32 << bits) - 1;
    let (mut acc, mut n, mut out) = (0u32, 0u32, Vec::with_capacity((data.len() * 8).div_ceil(bits as usize)));
    for b in data {
        acc = (acc << 8 | u32::from(*b)) & 0xffff;
        n += 8;
        while n >= bits {
            n -= bits;
            out.push((acc >> n & mask) as u8);
        }
    }
    if n > 0 {
        out.push((acc << (bits - n) & mask) as u8);
    }
    out
}

pub(crate) fn alphabet(data: &[u8], bits: u32, chars: &[u8]) -> String {
    regroup(data, bits).into_iter().map(|v| chars[v as usize] as char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cashaddr_spec_vectors() {
        let h20 = "F5BF48B397DAE70BE82B3CCA4793F8EB2B6CDAC9";
        let h24 = "7ADBF6C17084BC86C1706827B41A56F5CA32865925E946EA";
        let h28 = "3A84F9CF51AAE98A3BB3A78BF16A6183790B18719126325BFC0C075B";
        let h32 = "3173EF6623C6B48FFD1A3DCC0CC6489B0A07BB47A37F47CFEF4FE69DE825C060";
        let h40 = "C07138323E00FA4FC122D3B85B9628EA810B3F381706385E289B0B25631197D194B5C238BEB136FB";
        for (hash, kind, prefix, want) in [
            (h20, 0, "bitcoincash", "bitcoincash:qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg2"),
            (h20, 1, "bchtest", "bchtest:pr6m7j9njldwwzlg9v7v53unlr4jkmx6eyvwc0uz5t"),
            (h20, 1, "pref", "pref:pr6m7j9njldwwzlg9v7v53unlr4jkmx6ey65nvtks5"),
            (h20, 15, "prefix", "prefix:0r6m7j9njldwwzlg9v7v53unlr4jkmx6ey3qnjwsrf"),
            (h24, 0, "bitcoincash", "bitcoincash:q9adhakpwzztepkpwp5z0dq62m6u5v5xtyj7j3h2ws4mr9g0"),
            (h24, 15, "prefix", "prefix:09adhakpwzztepkpwp5z0dq62m6u5v5xtyj7j3h2p29kc2lp"),
            (h28, 0, "bitcoincash", "bitcoincash:qgagf7w02x4wnz3mkwnchut2vxphjzccwxgjvvjmlsxqwkcw59jxxuz"),
            (h28, 1, "pref", "pref:pgagf7w02x4wnz3mkwnchut2vxphjzccwxgjvvjmlsxqwkcrsr6gzkn"),
            (h28, 15, "prefix", "prefix:0gagf7w02x4wnz3mkwnchut2vxphjzccwxgjvvjmlsxqwkc5djw8s9g"),
            (h32, 0, "bitcoincash", "bitcoincash:qvch8mmxy0rtfrlarg7ucrxxfzds5pamg73h7370aa87d80gyhqxq5nlegake"),
            (h32, 15, "prefix", "prefix:0vch8mmxy0rtfrlarg7ucrxxfzds5pamg73h7370aa87d80gyhqxqsh6jgp6w"),
            (
                h40,
                0,
                "bitcoincash",
                "bitcoincash:qnq8zwpj8cq05n7pytfmskuk9r4gzzel8qtsvwz79zdskftrzxtar994cgutavfklv39gr3uvz",
            ),
            (h40, 1, "bchtest", "bchtest:pnq8zwpj8cq05n7pytfmskuk9r4gzzel8qtsvwz79zdskftrzxtar994cgutavfklvmgm6ynej"),
        ] {
            assert_eq!(cashaddr(prefix, kind, &hex::decode(hash).unwrap()).unwrap(), want);
        }
        assert!(cashaddr("bitcoincash", 0, &[0; 21]).is_err());
        let (kind, hash) =
            decode_cashaddr("bitcoincash:qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg2", "bitcoincash").unwrap();
        assert_eq!((kind, hex::encode_upper(hash)), (0, h20.to_owned()));
        assert_eq!(decode_cashaddr("QR6M7J9NJLDWWZLG9V7V53UNLR4JKMX6EYLEP8EKG2", "bitcoincash").unwrap().0, 0);
        for bad in [
            "bitcoincash:qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg3",
            "bchtest:pr6m7j9njldwwzlg9v7v53unlr4jkmx6eyvwc0uz5t",
            "bitcoincash:Qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekg2",
            "bitcoincash:qr6m7j9njldwwzlg9v7v53unlr4jkmx6eylep8ekgb",
        ] {
            assert!(decode_cashaddr(bad, "bitcoincash").is_err(), "{bad}");
        }
    }

    #[test]
    fn base58check_roundtrip_and_checksum() {
        let a = p2pkh(0, &[2; 33]);
        assert_eq!(decode_base58check(&a).unwrap()[0], 0);
        let mut broken = a.into_bytes();
        broken[5] = if broken[5] == b'2' { b'3' } else { b'2' };
        assert!(decode_base58check(std::str::from_utf8(&broken).unwrap()).is_err());
        assert!(decode_base58check("1").is_err());
        assert!(decode_base58check("0OIl").is_err());
    }

    #[test]
    fn eip55_spec_vectors_roundtrip() {
        for a in [
            "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed",
            "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
            "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB",
            "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
        ] {
            let bytes = parse_ethereum(a).unwrap();
            assert_eq!(eip55(&bytes), a);
            assert!(parse_ethereum(&a.to_lowercase()).is_ok());
        }
    }

    #[test]
    fn parse_ethereum_rejects_bad_input() {
        for a in [
            "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAeD",
            "5aaeb6053f3e94c9b9a09f33669435e7ef1beaed",
            "0x5aaeb6053f3e94c9b9a09f33669435e7ef1bea",
            "0x5aaeb6053f3e94c9b9a09f33669435e7ef1beaedz",
        ] {
            assert!(parse_ethereum(a).is_err(), "{a}");
        }
    }

    #[test]
    fn regroup_matches_rfc4648() {
        let b32 = |s: &[u8]| alphabet(s, 5, b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567");
        let b64 = |s: &[u8]| alphabet(s, 6, b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_");
        assert_eq!(b32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(b64(b"foobar"), "Zm9vYmFy");
        assert_eq!(b64(b"fo"), "Zm8");
        assert_eq!(b64(&[0xfb, 0xff]), "-_8");
    }
}
