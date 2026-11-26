use serde_json::Value;

use crate::derivation::EdKey;
use crate::error::{invalid, Result};
use crate::hash::sha256;
#[cfg(test)]
use crate::signing::hex_fixed;
use crate::signing::{base58, positive, uleb, Fields, Signed};

const SYSTEM_PROGRAM: [u8; 32] = [0; 32];
const COMPUTE_BUDGET_PROGRAM: [u8; 32] = [
    0x03, 0x06, 0x46, 0x6f, 0xe5, 0x21, 0x17, 0x32, 0xff, 0xec, 0xad, 0xba, 0x72, 0xc3, 0x9b, 0xe7, 0xbc, 0x8c, 0xe5,
    0xbb, 0xc5, 0xf7, 0x12, 0x6b, 0x2c, 0x43, 0x9b, 0x3a, 0x40, 0x00, 0x00, 0x00,
];
const TOKEN_PROGRAM: [u8; 32] = [
    0x06, 0xdd, 0xf6, 0xe1, 0xd7, 0x65, 0xa1, 0x93, 0xd9, 0xcb, 0xe1, 0x46, 0xce, 0xeb, 0x79, 0xac, 0x1c, 0xb4, 0x85,
    0xed, 0x5f, 0x5b, 0x37, 0x91, 0x3a, 0x8c, 0xf5, 0x85, 0x7e, 0xff, 0x00, 0xa9,
];
const TOKEN_2022_PROGRAM: [u8; 32] = [
    0x06, 0xdd, 0xf6, 0xe1, 0xee, 0x75, 0x8f, 0xde, 0x18, 0x42, 0x5d, 0xbc, 0xe4, 0x6c, 0xcd, 0xda, 0xb6, 0x1a, 0xfc,
    0x4d, 0x83, 0xb9, 0x0d, 0x27, 0xfe, 0xbd, 0xf9, 0x28, 0xd8, 0xa1, 0x8b, 0xfc,
];
const ASSOCIATED_TOKEN_PROGRAM: [u8; 32] = [
    0x8c, 0x97, 0x25, 0x8f, 0x4e, 0x24, 0x89, 0xf1, 0xbb, 0x3d, 0x10, 0x29, 0x14, 0x8e, 0x0d, 0x83, 0x0b, 0x5a, 0x13,
    0x99, 0xda, 0xff, 0x10, 0x84, 0x04, 0x8e, 0x7b, 0xd8, 0xdb, 0xe9, 0xf8, 0x59,
];
const PROGRAMS: [[u8; 32]; 5] =
    [SYSTEM_PROGRAM, COMPUTE_BUDGET_PROGRAM, TOKEN_PROGRAM, TOKEN_2022_PROGRAM, ASSOCIATED_TOKEN_PROGRAM];

struct Meta {
    key: [u8; 32],
    signer: bool,
    writable: bool,
}

struct Instruction {
    program: [u8; 32],
    accounts: Vec<Meta>,
    data: Vec<u8>,
}

const fn meta(key: [u8; 32], signer: bool, writable: bool) -> Meta {
    Meta { key, signer, writable }
}

pub fn sign(tx: &Value, key: &EdKey) -> Result<Signed> {
    let token = tx.get("mint").is_some();
    let allowed: &[&str] = match token {
        true => &[
            "to",
            "mint",
            "amount",
            "decimals",
            "tokenProgram",
            "createAccount",
            "recentBlockhash",
            "computeUnitLimit",
            "computeUnitPrice",
        ],
        false => &["to", "lamports", "recentBlockhash", "computeUnitLimit", "computeUnitPrice"],
    };
    let f = Fields::new(tx, allowed)?;
    let payer = key.public();
    let to = base58::<32>("to", f.str("to")?)?;
    if PROGRAMS.contains(&to) {
        return Err(invalid("refusing to send to a program id"));
    }
    let blockhash = base58::<32>("recentBlockhash", f.str("recentBlockhash")?)?;

    let budget = |op: u8, arg: Vec<u8>| Instruction {
        program: COMPUTE_BUDGET_PROGRAM,
        accounts: vec![],
        data: [vec![op], arg].concat(),
    };
    let mut instructions: Vec<Instruction> = [
        f.opt("computeUnitLimit", Fields::u32)?.map(|n| budget(2, n.to_le_bytes().to_vec())),
        f.opt("computeUnitPrice", Fields::u64)?.map(|n| budget(3, n.to_le_bytes().to_vec())),
    ]
    .into_iter()
    .flatten()
    .collect();

    match token {
        true => instructions.extend(token_transfer(&f, payer, to)?),
        false => {
            let lamports = positive("lamports", f.u64("lamports")?)?;
            instructions.push(Instruction {
                program: SYSTEM_PROGRAM,
                accounts: vec![meta(payer, true, true), meta(to, false, true)],
                data: [&2u32.to_le_bytes()[..], &lamports.to_le_bytes()].concat(),
            });
        }
    }

    let message = compile(payer, &blockhash, &instructions);
    let signature = key.sign(&message);
    Ok(Signed::new([&[1][..], &signature, &message].concat(), bs58::encode(signature).into_string()))
}

fn token_transfer(f: &Fields, owner: [u8; 32], to: [u8; 32]) -> Result<Vec<Instruction>> {
    if to == owner {
        return Err(invalid("refusing a token transfer to the sending wallet"));
    }
    let mint = base58::<32>("mint", f.str("mint")?)?;
    if PROGRAMS.contains(&mint) {
        return Err(invalid("mint cannot be a program id"));
    }
    let program = match f.opt("tokenProgram", Fields::str)? {
        None => TOKEN_PROGRAM,
        Some(s) => match base58::<32>("tokenProgram", s)? {
            p @ (TOKEN_PROGRAM | TOKEN_2022_PROGRAM) => p,
            _ => return Err(invalid(format!("tokenProgram must be SPL Token or Token-2022, got {s}"))),
        },
    };
    let amount = positive("amount", f.u64("amount")?)?;
    let decimals = u8::try_from(f.u64("decimals")?).map_err(|_| invalid("decimals exceeds u8"))?;
    let source = associated_token_account(&owner, &program, &mint);
    let destination = associated_token_account(&to, &program, &mint);

    let mut out = vec![];
    if f.bool("createAccount")?.unwrap_or(false) {
        out.push(Instruction {
            program: ASSOCIATED_TOKEN_PROGRAM,
            accounts: vec![
                meta(owner, true, true),
                meta(destination, false, true),
                meta(to, false, false),
                meta(mint, false, false),
                meta(SYSTEM_PROGRAM, false, false),
                meta(program, false, false),
            ],
            data: vec![1],
        });
    }
    out.push(Instruction {
        program,
        accounts: vec![
            meta(source, false, true),
            meta(mint, false, false),
            meta(destination, false, true),
            meta(owner, true, false),
        ],
        data: [&[12][..], &amount.to_le_bytes(), &[decimals]].concat(),
    });
    Ok(out)
}

fn compile(payer: [u8; 32], blockhash: &[u8; 32], instructions: &[Instruction]) -> Vec<u8> {
    let mut metas = vec![meta(payer, true, true)];
    let mut add = |m: Meta| match metas.iter_mut().find(|x| x.key == m.key) {
        Some(x) => (x.signer, x.writable) = (x.signer || m.signer, x.writable || m.writable),
        None => metas.push(m),
    };
    for ix in instructions {
        add(meta(ix.program, false, false));
        ix.accounts.iter().for_each(|m| add(meta(m.key, m.signer, m.writable)));
    }
    metas.sort_by_key(|m| (!m.signer, !m.writable));

    let count =
        |signer: bool, writable: bool| metas.iter().filter(|m| (m.signer, m.writable) == (signer, writable)).count();
    let signers = count(true, true) + count(true, false);
    let index = |k: &[u8; 32]| metas.iter().position(|m| &m.key == k).expect("every key was added") as u8;

    let mut message = vec![signers as u8, count(true, false) as u8, count(false, false) as u8];
    message.extend(uleb(metas.len() as u64));
    metas.iter().for_each(|m| message.extend(m.key));
    message.extend(blockhash);
    message.extend(uleb(instructions.len() as u64));
    for ix in instructions {
        message.push(index(&ix.program));
        message.extend(uleb(ix.accounts.len() as u64));
        message.extend(ix.accounts.iter().map(|m| index(&m.key)));
        message.extend(uleb(ix.data.len() as u64));
        message.extend(&ix.data);
    }
    message
}

pub fn associated_token_account(owner: &[u8; 32], token_program: &[u8; 32], mint: &[u8; 32]) -> [u8; 32] {
    (0..=255u8)
        .rev()
        .map(|bump| {
            sha256(
                &[&owner[..], token_program, mint, &[bump], &ASSOCIATED_TOKEN_PROGRAM, b"ProgramDerivedAddress"]
                    .concat(),
            )
        })
        .find(|h| ed25519_dalek::VerifyingKey::from_bytes(h).is_err())
        .expect("a bump off the curve exists with overwhelming probability")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associated_token_account_matches_spl() {
        let owner = hex_fixed::<32>("", "f036276246a75b9de3349ed42b15e232f6518fc20f5fcd4f1d64e81f9bd258f7").unwrap();
        let mint = base58::<32>("", "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v").unwrap();
        assert_eq!(
            hex::encode(associated_token_account(&owner, &TOKEN_PROGRAM, &mint)),
            "40d2f27c461f29e9feba1ab8acd39496a9c65b0ae62a713f01f941a993bf55ed"
        );
    }
}
