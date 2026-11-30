use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use md5::{Digest as Md5Digest, Md5};
use sha1::Sha1;
use sha2::{Digest as ShaDigest, Sha256};

use model::{ChecksumAlgorithm, ChecksumSpec, ChecksumStatus};

pub fn compute_file_checksum(
    path: &Path,
    algorithm: ChecksumAlgorithm,
) -> Result<String, io::Error> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 64 * 1024];

    match algorithm {
        ChecksumAlgorithm::Md5 => {
            let mut hasher = Md5::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                Md5Digest::update(&mut hasher, &buf[..n]);
            }
            Ok(hex::encode(Md5Digest::finalize(hasher)))
        }
        ChecksumAlgorithm::Sha1 => {
            let mut hasher = Sha1::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                ShaDigest::update(&mut hasher, &buf[..n]);
            }
            Ok(hex::encode(ShaDigest::finalize(hasher)))
        }
        ChecksumAlgorithm::Sha256 => {
            let mut hasher = Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                ShaDigest::update(&mut hasher, &buf[..n]);
            }
            Ok(hex::encode(ShaDigest::finalize(hasher)))
        }
        ChecksumAlgorithm::Crc32 => {
            let mut hasher = crc32fast::Hasher::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(format!("{:08x}", hasher.finalize()))
        }
    }
}

pub fn verify_file_checksum(path: &Path, spec: &ChecksumSpec) -> ChecksumStatus {
    match compute_file_checksum(path, spec.algorithm) {
        Ok(actual) => {
            let expected = spec.expected_hex.trim().to_ascii_lowercase();
            if actual == expected {
                ChecksumStatus::Matched
            } else {
                ChecksumStatus::Mismatch { actual_hex: actual }
            }
        }
        Err(e) => ChecksumStatus::Error(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn test_checksum_verification() {
        let tmp = std::env::temp_dir().join(format!("yoink_cksum_{}.txt", std::process::id()));
        {
            let mut f = File::create(&tmp).unwrap();
            f.write_all(b"yoink").unwrap();
        }
        let spec = ChecksumSpec {
            algorithm: ChecksumAlgorithm::Sha256,
            expected_hex: "069f900208c2e38f9f8e8c8c5e3a5b0a6e0f0e0e0e0e0e0e0e0e0e0e0e0e0e0e"
                .to_string(),
        };
        let actual = compute_file_checksum(&tmp, ChecksumAlgorithm::Sha256).unwrap();
        let matched = verify_file_checksum(
            &tmp,
            &ChecksumSpec {
                algorithm: ChecksumAlgorithm::Sha256,
                expected_hex: actual.clone(),
            },
        );
        assert_eq!(matched, ChecksumStatus::Matched);
        let mismatched = verify_file_checksum(&tmp, &spec);
        assert!(matches!(mismatched, ChecksumStatus::Mismatch { .. }));
        let _ = std::fs::remove_file(tmp);
    }
}
