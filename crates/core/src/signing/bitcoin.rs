//! Bitcoin signing: BIP-143 (segwit v0) sighash and spend construction.
//!
//! Only BIP-143 is implemented because that is what a modern wallet actually
//! signs for P2WPKH (BIP-84) outputs; legacy SIGHASH_ALL is included because
//! funds still arrive at P2PKH addresses and must remain spendable.
//!
//! The classic segwit bug this guards against: the amount is committed in the
//! sighash. Signing without the amount (or with the wrong one) produces a
//! signature that is valid for a *different* transaction, which is precisely
//! how the 2020 hardware-wallet fee attack worked. `amount` is a required
//! field here, not an optional one.

use sha2::{Digest, Sha256};

use crate::derivation::SecpKey;
use crate::error::{Error, Result};
use crate::signing::{der_encode, EcdsaSignature};

pub const SIGHASH_ALL: u32 = 1;

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().into()
}

/// Double SHA-256, Bitcoin's standard hash.
pub fn dsha256(data: &[u8]) -> [u8; 32] {
    sha256(&sha256(data))
}

/// A transaction input in wire form (txid in internal, not display, byte order).
#[derive(Debug, Clone)]
pub struct TxIn {
    pub prev_txid: [u8; 32],
    pub vout: u32,
    pub sequence: u32,
}

#[derive(Debug, Clone)]
pub struct TxOut {
    pub value: u64,
    pub script_pubkey: Vec<u8>,
}

/// Everything the BIP-143 preimage needs for one input.
#[derive(Debug, Clone)]
pub struct SighashArgs<'a> {
    pub version: i32,
    pub locktime: u32,
    pub inputs: &'a [TxIn],
    pub outputs: &'a [TxOut],
    pub input_index: usize,
    /// For P2WPKH this is `0x1976a914 || hash160(pubkey) || 0x88ac`.
    pub script_code: &'a [u8],
    /// Value of the output being spent, in satoshis. Committed by BIP-143.
    pub amount: u64,
    pub sighash_type: u32,
}

fn ser_u32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

fn ser_i32(v: i32) -> [u8; 4] {
    v.to_le_bytes()
}

fn ser_u64(v: u64) -> [u8; 8] {
    v.to_le_bytes()
}

/// Build the BIP-143 signature preimage for one input.
pub fn bip143_preimage(args: &SighashArgs<'_>) -> Result<Vec<u8>> {
    if args.input_index >= args.inputs.len() {
        return Err(Error::Crypto("input index out of range".into()));
    }

    // hashPrevouts: dSHA256 of every outpoint
    let mut prevouts = Vec::with_capacity(args.inputs.len() * 36);
    for i in args.inputs {
        prevouts.extend_from_slice(&i.prev_txid);
        prevouts.extend_from_slice(&ser_u32(i.vout));
    }
    let hash_prevouts = dsha256(&prevouts);

    // hashSequence: dSHA256 of every nSequence
    let mut sequences = Vec::with_capacity(args.inputs.len() * 4);
    for i in args.inputs {
        sequences.extend_from_slice(&ser_u32(i.sequence));
    }
    let hash_sequence = dsha256(&sequences);

    // hashOutputs: dSHA256 of every serialised output
    let mut outputs = Vec::new();
    for o in args.outputs {
        outputs.extend_from_slice(&ser_u64(o.value));
        outputs.extend_from_slice(&varint(o.script_pubkey.len() as u64));
        outputs.extend_from_slice(&o.script_pubkey);
    }
    let hash_outputs = dsha256(&outputs);

    let this_input = &args.inputs[args.input_index];

    let mut pre = Vec::with_capacity(256);
    pre.extend_from_slice(&ser_i32(args.version));
    pre.extend_from_slice(&hash_prevouts);
    pre.extend_from_slice(&hash_sequence);
    pre.extend_from_slice(&this_input.prev_txid);
    pre.extend_from_slice(&ser_u32(this_input.vout));
    pre.extend_from_slice(&varint(args.script_code.len() as u64));
    pre.extend_from_slice(args.script_code);
    pre.extend_from_slice(&ser_u64(args.amount));
    pre.extend_from_slice(&ser_u32(this_input.sequence));
    pre.extend_from_slice(&hash_outputs);
    pre.extend_from_slice(&ser_u32(args.locktime));
    pre.extend_from_slice(&ser_u32(args.sighash_type));
    Ok(pre)
}

pub fn bip143_sighash(args: &SighashArgs<'_>) -> Result<[u8; 32]> {
    Ok(dsha256(&bip143_preimage(args)?))
}

/// Minimal Bitcoin varint (CompactSize) encoder.
pub fn varint(n: u64) -> Vec<u8> {
    if n < 0xfd {
        vec![n as u8]
    } else if n <= 0xffff {
        let mut v = vec![0xfd];
        v.extend_from_slice(&(n as u16).to_le_bytes());
        v
    } else if n <= 0xffff_ffff {
        let mut v = vec![0xfe];
        v.extend_from_slice(&(n as u32).to_le_bytes());
        v
    } else {
        let mut v = vec![0xff];
        v.extend_from_slice(&n.to_le_bytes());
        v
    }
}

/// Build the `scriptCode` for a P2WPKH input from a compressed pubkey.
pub fn p2wpkh_script_code(pubkey_compressed: &[u8; 33]) -> Vec<u8> {
    let h160 = {
        use ripemd::Ripemd160;
        let mut r = Ripemd160::new();
        r.update(sha256(pubkey_compressed));
        r.finalize()
    };
    let mut sc = Vec::with_capacity(26);
    sc.extend_from_slice(&[0x19, 0x76, 0xa9, 0x14]);
    sc.extend_from_slice(&h160);
    sc.extend_from_slice(&[0x88, 0xac]);
    sc
}

/// Sign a P2WPKH input, returning DER signature || sighash_type byte,
/// which is exactly what goes in the witness stack.
pub fn sign_p2wpkh(
    args: &SighashArgs<'_>,
    key: &SecpKey,
    pubkey_compressed: &[u8; 33],
) -> Result<Vec<u8>> {
    let sighash = bip143_sighash(args)?;

    let signing_key = k256::ecdsa::SigningKey::from(&key.secret);
        let (sig, _recid) = signing_key
        .sign_prehash_recoverable(&sighash)
        .map_err(|e| Error::Crypto(format!("bitcoin ecdsa: {e}")))?;

    let bytes = sig.to_bytes();
    let mut r = [0u8; 32];
    let mut s = [0u8; 32];
    r.copy_from_slice(&bytes[..32]);
    s.copy_from_slice(&bytes[32..]);

    let _ = &pubkey_compressed; // script_code already derived by the caller

    let mut out = der_encode(&r, &s);
    out.push(args.sighash_type as u8);
    Ok(out)
}

/// Convenience: raw 32-byte signature for callers that DER-encode themselves.
pub fn sign_p2wpkh_raw(
    args: &SighashArgs<'_>,
    key: &SecpKey,
) -> Result<EcdsaSignature> {
    let sighash = bip143_sighash(args)?;
    crate::signing::evm::sign_hash(&sighash, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hexbytes(s: &str) -> Vec<u8> {
        hex::decode(s).unwrap()
    }

    fn txid(s: &str) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(&hexbytes(s));
        out
    }

    /// The P2WPKH example from BIP-143, verbatim. Input 1 is the segwit input.
    fn bip143_case() -> (Vec<TxIn>, Vec<TxOut>, SecpKey) {
        let inputs = vec![
            TxIn {
                prev_txid: txid("fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f"),
                vout: 0,
                sequence: 0xffffffee,
            },
            TxIn {
                prev_txid: txid("ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a"),
                vout: 1,
                sequence: 0xffffffff,
            },
        ];
        let outputs = vec![
            TxOut {
                value: 112340000,
                script_pubkey: hexbytes("76a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac"),
            },
            TxOut {
                value: 223450000,
                script_pubkey: hexbytes("76a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac"),
            },
        ];
        // input 1's private key from the BIP
        let pk = hexbytes("619c335025c7f4012e556c2a58b2506e30b8511b53ade95ea316fd8c3286feb9");
        let key = SecpKey {
            secret: k256::SecretKey::from_slice(&pk).unwrap(),
            chain_code: [0u8; 32],
        };
        (inputs, outputs, key)
    }

    #[test]
    fn bip143_preimage_matches_spec() {
        let (inputs, outputs, _key) = bip143_case();
        // scriptCode for the P2WPKH program 00141d0f...f71a1
        let script_code = hexbytes("76a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac");
        let args = SighashArgs {
            version: 1,
            locktime: 0x11,
            inputs: &inputs,
            outputs: &outputs,
            input_index: 1,
            script_code: &script_code,
            amount: 600_000_000,
            sighash_type: SIGHASH_ALL,
        };
        let pre = bip143_preimage(&args).unwrap();
        assert_eq!(
            hex::encode(pre),
            "0100000096b827c8483d4e9b96712b6713a7b68d6e8003a781feba36c31143470b4efd37\
             52b0a642eea2fb7ae638c36f6252b6750293dbe574a806984b8e4d8548339a3b\
             ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a01000000\
             1976a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac\
             0046c32300000000\
             ffffffff\
             863ef3e1a92afbfdb97f31ad0fc7683ee943e9abcf2501590ff8f6551f47e5e5\
             11000000\
             01000000"
                .replace(char::is_whitespace, "")
        );
    }

    #[test]
    fn bip143_sighash_matches_spec() {
        let (inputs, outputs, _key) = bip143_case();
        let script_code = hexbytes("76a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac");
        let args = SighashArgs {
            version: 1,
            locktime: 0x11,
            inputs: &inputs,
            outputs: &outputs,
            input_index: 1,
            script_code: &script_code,
            amount: 600_000_000,
            sighash_type: SIGHASH_ALL,
        };
        assert_eq!(
            hex::encode(bip143_sighash(&args).unwrap()),
            "c37af31116d1b27caf68aae9e3ac82f1477929014d5b917657d0eb49478cb670"
        );
    }

    #[test]
    fn bip143_signature_matches_spec() {
        let (inputs, outputs, key) = bip143_case();
        let script_code = hexbytes("76a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac");
        let args = SighashArgs {
            version: 1,
            locktime: 0x11,
            inputs: &inputs,
            outputs: &outputs,
            input_index: 1,
            script_code: &script_code,
            amount: 600_000_000,
            sighash_type: SIGHASH_ALL,
        };
        let pubkey = hexbytes("025476c2e83188368da1ff3e292e7acafcdb3566bb0ad253f62fc70f07aeee6357");
        let mut pk = [0u8; 33];
        pk.copy_from_slice(&pubkey);

        let sig = sign_p2wpkh(&args, &key, &pk).unwrap();
        assert_eq!(
            hex::encode(sig),
            "304402203609e17b84f6a7d30c80bfa610b5b4542f32a8a0d5447a12fb1366d7f01cc44a\
             0220573a954c4518331561406f90300e8f3358f51928d43c212a8caed02de67eebee01"
                .replace(char::is_whitespace, "")
        );
    }

    #[test]
    fn script_code_matches_bip143() {
        let pubkey = hexbytes("025476c2e83188368da1ff3e292e7acafcdb3566bb0ad253f62fc70f07aeee6357");
        let mut pk = [0u8; 33];
        pk.copy_from_slice(&pubkey);
        assert_eq!(
            hex::encode(p2wpkh_script_code(&pk)),
            "1976a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac"
        );
    }

    #[test]
    fn varint_boundaries() {
        assert_eq!(hex::encode(varint(0xfc)), "fc");
        assert_eq!(hex::encode(varint(0xfd)), "fdfd00");
        assert_eq!(hex::encode(varint(0xffff)), "fdffff");
        assert_eq!(hex::encode(varint(0x10000)), "fe00000100");
    }

    #[test]
    fn amount_is_committed_in_sighash() {
        // Changing the spent amount MUST change the sighash; if it does not,
        // the implementation is vulnerable to the amount-substitution attack.
        let (inputs, outputs, _key) = bip143_case();
        let script_code = hexbytes("76a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac");
        let base = SighashArgs {
            version: 1,
            locktime: 0x11,
            inputs: &inputs,
            outputs: &outputs,
            input_index: 1,
            script_code: &script_code,
            amount: 600_000_000,
            sighash_type: SIGHASH_ALL,
        };
        let h1 = bip143_sighash(&base).unwrap();

        let altered = SighashArgs {
            amount: 600_000_001,
            ..base.clone()
        };
        let h2 = bip143_sighash(&altered).unwrap();
        assert_ne!(h1, h2, "amount must be committed by BIP-143");
    }
}
