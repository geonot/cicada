use crate::derivation::SecpKey;
use crate::error::{invalid, Result};
use crate::hash::{dsha256, hash160};
use crate::signing::sign_prehash;

pub const SIGHASH_ALL: u8 = 1;

#[derive(Debug, Clone)]
pub struct Input {
    pub txid: [u8; 32],
    pub vout: u32,
    pub sequence: u32,
}

#[derive(Debug, Clone)]
pub struct Output {
    pub value: u64,
    pub script_pubkey: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Transaction {
    pub version: i32,
    pub inputs: Vec<Input>,
    pub outputs: Vec<Output>,
    pub locktime: u32,
}

impl Transaction {
    pub fn bip143_preimage(&self, index: usize, script_code: &[u8], amount: u64) -> Result<Vec<u8>> {
        let input = self.inputs.get(index).ok_or_else(|| invalid(format!("input {index} out of range")))?;
        let prevouts: Vec<u8> =
            self.inputs.iter().flat_map(|i| [&i.txid[..], &i.vout.to_le_bytes()].concat()).collect();
        let sequences: Vec<u8> = self.inputs.iter().flat_map(|i| i.sequence.to_le_bytes()).collect();
        let outputs: Vec<u8> = self
            .outputs
            .iter()
            .flat_map(|o| [&o.value.to_le_bytes()[..], &script(&o.script_pubkey)].concat())
            .collect();
        Ok([
            &self.version.to_le_bytes()[..],
            &dsha256(&prevouts),
            &dsha256(&sequences),
            &input.txid,
            &input.vout.to_le_bytes(),
            &script(script_code),
            &amount.to_le_bytes(),
            &input.sequence.to_le_bytes(),
            &dsha256(&outputs),
            &self.locktime.to_le_bytes(),
            &u32::from(SIGHASH_ALL).to_le_bytes(),
        ]
        .concat())
    }

    pub fn sign_p2wpkh(&self, index: usize, amount: u64, key: &SecpKey) -> Result<Vec<u8>> {
        let code = p2wpkh_script_code(&key.public_compressed());
        let mut sig = sign_prehash(key, &dsha256(&self.bip143_preimage(index, &code, amount)?)).der();
        sig.push(SIGHASH_ALL);
        Ok(sig)
    }
}

pub fn p2wpkh_script_code(pubkey: &[u8; 33]) -> Vec<u8> {
    [&[0x76, 0xa9, 0x14][..], &hash160(pubkey), &[0x88, 0xac]].concat()
}

pub fn compact_size(n: u64) -> Vec<u8> {
    match n {
        0..=0xfc => vec![n as u8],
        0xfd..=0xffff => [&[0xfd][..], &(n as u16).to_le_bytes()].concat(),
        0x1_0000..=0xffff_ffff => [&[0xfe][..], &(n as u32).to_le_bytes()].concat(),
        _ => [&[0xff][..], &n.to_le_bytes()].concat(),
    }
}

fn script(s: &[u8]) -> Vec<u8> {
    [compact_size(s.len() as u64), s.to_vec()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> Vec<u8> {
        hex::decode(s.replace(char::is_whitespace, "")).unwrap()
    }

    fn bip143_p2wpkh() -> (Transaction, SecpKey) {
        let input = |txid: &str, vout, sequence| Input { txid: h(txid).try_into().unwrap(), vout, sequence };
        let output = |value, spk: &str| Output { value, script_pubkey: h(spk) };
        let tx = Transaction {
            version: 1,
            inputs: vec![
                input("fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f", 0, 0xffffffee),
                input("ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a", 1, 0xffffffff),
            ],
            outputs: vec![
                output(112340000, "76a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac"),
                output(223450000, "76a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac"),
            ],
            locktime: 0x11,
        };
        (tx, SecpKey::from_bytes(&h("619c335025c7f4012e556c2a58b2506e30b8511b53ade95ea316fd8c3286feb9")).unwrap())
    }

    #[test]
    fn bip143_p2wpkh_vector() {
        let (tx, key) = bip143_p2wpkh();
        let code = p2wpkh_script_code(&key.public_compressed());
        assert_eq!(hex::encode(&code), "76a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac");
        let pre = tx.bip143_preimage(1, &code, 600_000_000).unwrap();
        assert_eq!(
            pre,
            h("0100000096b827c8483d4e9b96712b6713a7b68d6e8003a781feba36c31143470b4efd37
               52b0a642eea2fb7ae638c36f6252b6750293dbe574a806984b8e4d8548339a3b
               ef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a01000000
               1976a9141d0f172a0ecb48aee1be1f2687d2963ae33f71a188ac 0046c32300000000 ffffffff
               863ef3e1a92afbfdb97f31ad0fc7683ee943e9abcf2501590ff8f6551f47e5e5 11000000 01000000")
        );
        assert_eq!(hex::encode(dsha256(&pre)), "c37af31116d1b27caf68aae9e3ac82f1477929014d5b917657d0eb49478cb670");
        assert_eq!(
            tx.sign_p2wpkh(1, 600_000_000, &key).unwrap(),
            h("304402203609e17b84f6a7d30c80bfa610b5b4542f32a8a0d5447a12fb1366d7f01cc44a
               0220573a954c4518331561406f90300e8f3358f51928d43c212a8caed02de67eebee01")
        );
    }

    #[test]
    fn amount_is_committed() {
        let (tx, key) = bip143_p2wpkh();
        assert_ne!(tx.sign_p2wpkh(1, 600_000_000, &key).unwrap(), tx.sign_p2wpkh(1, 600_000_001, &key).unwrap());
        assert!(tx.sign_p2wpkh(2, 1, &key).is_err());
    }

    #[test]
    fn compact_size_boundaries() {
        for (n, want) in [
            (0xfc, "fc"),
            (0xfd, "fdfd00"),
            (0xffff, "fdffff"),
            (0x10000, "fe00000100"),
            (1 << 32, "ff0000000001000000"),
        ] {
            assert_eq!(hex::encode(compact_size(n)), want);
        }
    }
}
