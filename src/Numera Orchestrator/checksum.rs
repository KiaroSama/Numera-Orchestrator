use sha2::{Digest, Sha256};

/// Stable uppercase SHA-256 representation used in version 1 and 2 installation receipts.
pub fn digest(data: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(64);
    for byte in Sha256::digest(data) {
        out.push(HEX[usize::from(byte >> 4)] as char);
        out.push(HEX[usize::from(byte & 15)] as char);
    }
    out
}

#[test]
fn preserves_leading_zeroes_and_case() {
    assert_eq!(
        digest(b"abc"),
        "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD"
    );
}
