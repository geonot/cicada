use k256::elliptic_curve::PrimeField;
use k256::schnorr::SigningKey;
use k256::{NonZeroScalar, Scalar};

use crate::derivation::SecpKey;
use crate::error::{Error, Result};
use crate::hash::tagged;

pub fn output_key(key: &SecpKey) -> Result<SigningKey> {
    let internal = SigningKey::from_bytes(&key.signing_key().to_bytes()).map_err(|_| Error::InvalidPrivateKey)?;
    let x = internal.verifying_key().to_bytes();
    let t = Option::<Scalar>::from(Scalar::from_repr(tagged("TapTweak", &[&x]).into()))
        .ok_or_else(|| Error::Crypto("taproot tweak exceeds the group order".into()))?;
    let tweaked = Option::<NonZeroScalar>::from(NonZeroScalar::new(**internal.as_nonzero_scalar() + t))
        .ok_or_else(|| Error::Crypto("taproot tweak produced the zero key".into()))?;
    Ok(SigningKey::from(tweaked))
}

pub fn output_x(key: &SecpKey) -> Result<[u8; 32]> {
    Ok(output_key(key)?.verifying_key().to_bytes().into())
}

pub fn script(key: &SecpKey) -> Result<Vec<u8>> {
    Ok([&[0x51, 0x20][..], &output_x(key)?].concat())
}

pub fn sign(key: &SecpKey, digest: &[u8; 32]) -> Result<[u8; 64]> {
    let sig = output_key(key)?
        .sign_prehash_with_aux_rand(digest, &[0; 32])
        .map_err(|_| Error::Crypto("schnorr signing failed".into()))?;
    Ok(sig.to_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_path_signature_verifies_under_output_key() {
        let key = SecpKey::from_bytes(&[0x46; 32]).unwrap();
        let out = output_key(&key).unwrap();
        let digest = [7u8; 32];
        let sig = sign(&key, &digest).unwrap();
        let vk = k256::schnorr::VerifyingKey::from_bytes(&out.verifying_key().to_bytes()).unwrap();
        let sig = k256::schnorr::Signature::try_from(&sig[..]).unwrap();
        assert!(vk.verify_raw(&digest, &sig).is_ok());
    }
}
