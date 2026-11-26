pub fn bytes(data: &[u8]) -> Vec<u8> {
    match data {
        [b] if *b < 0x80 => vec![*b],
        _ => [prefix(data.len(), 0x80), data.to_vec()].concat(),
    }
}

pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
    let payload = items.concat();
    [prefix(payload.len(), 0xc0), payload].concat()
}

pub fn uint(value: u128) -> Vec<u8> {
    uint_be(&value.to_be_bytes())
}

pub fn uint_be(be: &[u8]) -> Vec<u8> {
    bytes(&be[be.iter().position(|b| *b != 0).unwrap_or(be.len())..])
}

fn prefix(len: usize, offset: u8) -> Vec<u8> {
    if len <= 55 {
        return vec![offset + len as u8];
    }
    let be = len.to_be_bytes();
    let be = &be[be.iter().position(|b| *b != 0).unwrap()..];
    [vec![offset + 55 + be.len() as u8], be.to_vec()].concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_examples() {
        let h = hex::encode;
        assert_eq!(h(bytes(b"dog")), "83646f67");
        assert_eq!(h(bytes(b"")), "80");
        assert_eq!(h(bytes(&[0x00])), "00");
        assert_eq!(h(bytes(&[0x80])), "8180");
        assert_eq!(h(list(&[bytes(b"cat"), bytes(b"dog")])), "c88363617483646f67");
        assert_eq!(h(list(&[])), "c0");
        assert_eq!(h(uint(0)), "80");
        assert_eq!(h(uint(15)), "0f");
        assert_eq!(h(uint(127)), "7f");
        assert_eq!(h(uint(128)), "8180");
        assert_eq!(h(uint(1024)), "820400");
        assert_eq!(h(uint_be(&[0, 0, 1, 2])), "820102");
        assert_eq!(h(uint_be(&[0; 32])), "80");
    }

    #[test]
    fn long_payloads_use_length_of_length() {
        let s = bytes(&[0xaa; 56]);
        assert_eq!((s[0], s[1], s.len()), (0xb8, 56, 58));
        let s = bytes(&[0xaa; 1024]);
        assert_eq!(&s[..3], &[0xb9, 0x04, 0x00]);
        let l = list(&[bytes(&[0xaa; 60])]);
        assert_eq!(&l[..2], &[0xf8, 62]);
    }
}
