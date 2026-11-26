use serde_json::Value;

use crate::derivation::EdKey;
use crate::error::{invalid, Result};
use crate::signing::{base58, positive, uleb, Fields, Signed};

const SYSTEM_PROGRAM: [u8; 32] = [0; 32];
const COMPUTE_BUDGET_PROGRAM: [u8; 32] = [
    0x03, 0x06, 0x46, 0x6f, 0xe5, 0x21, 0x17, 0x32, 0xff, 0xec, 0xad, 0xba, 0x72, 0xc3, 0x9b, 0xe7, 0xbc, 0x8c, 0xe5,
    0xbb, 0xc5, 0xf7, 0x12, 0x6b, 0x2c, 0x43, 0x9b, 0x3a, 0x40, 0x00, 0x00, 0x00,
];

struct Instruction {
    program: [u8; 32],
    writable: Vec<[u8; 32]>,
    data: Vec<u8>,
}

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let f = Fields::new(tx, &["to", "lamports", "recentBlockhash", "computeUnitLimit", "computeUnitPrice"])?;
    let payer = key.public();
    let to = base58::<32>("to", f.str("to")?)?;
    if [SYSTEM_PROGRAM, COMPUTE_BUDGET_PROGRAM].contains(&to) {
        return Err(invalid("refusing to send to a program id"));
    }
    let lamports = positive("lamports", f.u64("lamports")?)?;
    let blockhash = base58::<32>("recentBlockhash", f.str("recentBlockhash")?)?;

    let budget = |op: u8, arg: Vec<u8>| Instruction {
        program: COMPUTE_BUDGET_PROGRAM,
        writable: vec![],
        data: [vec![op], arg].concat(),
    };
    let instructions: Vec<Instruction> = [
        f.opt("computeUnitLimit", Fields::u32)?.map(|n| budget(2, n.to_le_bytes().to_vec())),
        f.opt("computeUnitPrice", Fields::u64)?.map(|n| budget(3, n.to_le_bytes().to_vec())),
        Some(Instruction {
            program: SYSTEM_PROGRAM,
            writable: vec![payer, to],
            data: [&2u32.to_le_bytes()[..], &lamports.to_le_bytes()].concat(),
        }),
    ]
    .into_iter()
    .flatten()
    .collect();

    let mut writable = vec![payer];
    let mut readonly = vec![];
    for ix in &instructions {
        readonly.push(ix.program);
        writable.extend(&ix.writable);
    }
    let mut keys: Vec<[u8; 32]> = vec![];
    for k in writable.iter().chain(&readonly) {
        if !keys.contains(k) {
            keys.push(*k);
        }
    }
    let readonly_count = keys.iter().filter(|k| !writable.contains(k)).count();
    let index = |k: &[u8; 32]| keys.iter().position(|x| x == k).unwrap() as u8;

    let mut message = vec![1, 0, readonly_count as u8];
    message.extend(uleb(keys.len() as u64));
    keys.iter().for_each(|k| message.extend(k));
    message.extend(blockhash);
    message.extend(uleb(instructions.len() as u64));
    for ix in &instructions {
        message.push(index(&ix.program));
        message.extend(uleb(ix.writable.len() as u64));
        message.extend(ix.writable.iter().map(index));
        message.extend(uleb(ix.data.len() as u64));
        message.extend(&ix.data);
    }

    let signature = key.sign(&message);
    Ok(Signed::new([&[1][..], &signature, &message].concat(), bs58::encode(signature).into_string()))
}
