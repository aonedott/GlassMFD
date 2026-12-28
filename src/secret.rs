//! Codes, proofs, certificates and stored secrets, all with what is built into Windows.
use crate::http2::bad;
use schannel::RawPointer;
use schannel::cert_context::CertContext;
use schannel::schannel_cred::{Direction, Protocol, SchannelCred};
use std::ffi::c_void;
use std::io;
use windows::Win32::Foundation::{HLOCAL, LocalFree, SYSTEMTIME};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::WindowsProgramming::GetComputerNameW;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789"; // no I, O, 0 or 1

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    unsafe { BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }.ok().unwrap(); // never go on with a guessable secret
    b
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha256(key: Option<&[u8]>, b: &[u8]) -> [u8; 32] {
    let (mut o, kind) = ([0; 32], if key.is_some() { BCRYPT_HMAC_SHA256_ALG_HANDLE } else { BCRYPT_SHA256_ALG_HANDLE });
    unsafe { BCryptHash(kind, key, b, &mut o) }.ok().unwrap();
    o
}

pub fn hash(b: &[u8]) -> String {
    hex(&sha256(None, b))
}

pub fn code() -> String {
    random::<8>().iter().map(|b| ALPHABET[*b as usize & 31] as char).collect()
}

pub fn clean(code: &str) -> String {
    code.to_ascii_uppercase().chars().filter(|c| c.is_ascii() && ALPHABET.contains(&(*c as u8))).collect()
}

/// Takes as long for a wrong answer as for a right one.
pub fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

/// Both sides prove they know the pairing code and see the same certificate, so nobody in between
/// can pose as the hub. The slow key keeps the code from being guessed out of the proof.
pub fn pair_key(code: &str, nonce: &str) -> [u8; 32] {
    let (mut key, salt) = ([0; 32], format!("glasspit pairing {nonce}"));
    unsafe { BCryptDeriveKeyPBKDF2(BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(clean(code).as_bytes()), Some(salt.as_bytes()), 150000, &mut key, 0) }.ok().unwrap();
    key
}

pub fn proof(key: &[u8], side: &str, nonce: &str, fingerprint: &str) -> String {
    hex(&sha256(Some(key), format!("{side}|{nonce}|{fingerprint}").as_bytes()))
}

fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr().cast_mut() }
}

/// Copies what Windows allocated, and frees it.
unsafe fn own(b: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = std::slice::from_raw_parts(b.pbData, b.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(b.pbData.cast())));
        v
    }
}

/// Encrypted for this Windows user, as base64.
pub fn protect(b: &[u8]) -> String {
    let mut o = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if b.is_empty() || CryptProtectData(&blob(b), PCWSTR::null(), None, None, None, 0, &mut o).is_err() {
            return String::new();
        }
        let (secret, mut size) = (own(o), 0);
        let flags = CRYPT_STRING(CRYPT_STRING_BASE64.0 | CRYPT_STRING_NOCRLF);
        let _ = CryptBinaryToStringW(&secret, flags, None, &mut size);
        let mut text = vec![0; size as usize];
        let _ = CryptBinaryToStringW(&secret, flags, Some(PWSTR(text.as_mut_ptr())), &mut size);
        String::from_utf16_lossy(&text[..size as usize])
    }
}

/// Empty when the text was made on another PC or by another user.
pub fn unprotect(s: &str) -> Vec<u8> {
    let mut size = 0;
    unsafe {
        let text: Vec<u16> = s.encode_utf16().collect();
        if s.is_empty() || CryptStringToBinaryW(&text, CRYPT_STRING_BASE64, None, &mut size, None, None).is_err() {
            return Vec::new();
        }
        let (mut b, mut o) = (vec![0; size as usize], CRYPT_INTEGER_BLOB::default());
        if CryptStringToBinaryW(&text, CRYPT_STRING_BASE64, Some(b.as_mut_ptr()), &mut size, None, None).is_err()
            || CryptUnprotectData(&blob(&b), None, None, None, None, 0, &mut o).is_err()
        {
            return Vec::new();
        }
        own(o)
    }
}

/// This PC's name, for other devices to show.
pub fn machine() -> String {
    let (mut b, mut n) = ([0; 64], 64);
    unsafe { GetComputerNameW(Some(PWSTR(b.as_mut_ptr())), &mut n) }.map_or("PC".into(), |_| String::from_utf16_lossy(&b[..n as usize]))
}

/// A new self-signed certificate with its key, as a PFX file without a password.
pub fn new_certificate() -> windows::core::Result<Vec<u8>> {
    unsafe {
        let (mut provider, mut key) = Default::default();
        NCryptOpenStorageProvider(&mut provider, MS_KEY_STORAGE_PROVIDER, 0)?;
        // The key only gets a name on this PC while the certificate is made.
        let name = HSTRING::from(format!("glasspit-{}", hex(&random::<8>())));
        NCryptCreatePersistedKey(provider, &mut key, BCRYPT_RSA_ALGORITHM, &name, CERT_KEY_SPEC(0), NCRYPT_FLAGS(0))?;
        let made = make_pfx(key, &name);
        let _ = NCryptDeleteKey(key, 0);
        let _ = NCryptFreeObject(NCRYPT_HANDLE(provider.0));
        made
    }
}

unsafe fn make_pfx(key: NCRYPT_KEY_HANDLE, name: &HSTRING) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let h = NCRYPT_HANDLE(key.0);
        NCryptSetProperty(h, NCRYPT_LENGTH_PROPERTY, &2048u32.to_ne_bytes(), NCRYPT_FLAGS(0))?;
        NCryptSetProperty(h, NCRYPT_EXPORT_POLICY_PROPERTY, &(NCRYPT_ALLOW_EXPORT_FLAG | NCRYPT_ALLOW_PLAINTEXT_EXPORT_FLAG).to_ne_bytes(), NCRYPT_FLAGS(0))?;
        NCryptFinalizeKey(key, NCRYPT_FLAGS(0))?;
        let (mut subject, mut size) = ([0; 128], 128);
        CertStrToNameW(X509_ASN_ENCODING, w!("CN=Glasspit hub"), CERT_X500_NAME_STR, None, Some(subject.as_mut_ptr()), &mut size, None)?;
        let info = CRYPT_KEY_PROV_INFO { pwszContainerName: PWSTR(name.as_ptr().cast_mut()), pwszProvName: PWSTR(MS_KEY_STORAGE_PROVIDER.0.cast_mut()), ..Default::default() };
        let method = CRYPT_ALGORITHM_IDENTIFIER { pszObjId: windows::core::PSTR(szOID_RSA_SHA256RSA.0.cast_mut()), ..Default::default() };
        let day = |after: f64| {
            let t = ((crate::atlas::now() + after * 86400.0 + 11644473600.0) * 1e7) as u64;
            let t = windows::Win32::Foundation::FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
            let mut s = SYSTEMTIME::default();
            windows::Win32::System::Time::FileTimeToSystemTime(&t, &mut s).map(|_| s)
        };
        let cert = CertCreateSelfSignCertificate(
            Some(HCRYPTPROV_OR_NCRYPT_KEY_HANDLE(key.0)),
            &blob(&subject[..size as usize]),
            CERT_CREATE_SELFSIGN_FLAGS(0),
            Some(&info),
            Some(&method),
            Some(&day(-1.0)?),
            Some(&day(3653.0)?),
            None,
        );
        if cert.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        let store = CertOpenStore(CERT_STORE_PROV_MEMORY, CERT_QUERY_ENCODING_TYPE(0), None, CERT_OPEN_STORE_FLAGS(0), None)?;
        let mut pfx = CRYPT_INTEGER_BLOB::default();
        let flags = EXPORT_PRIVATE_KEYS | REPORT_NOT_ABLE_TO_EXPORT_PRIVATE_KEY;
        let mut bytes = Vec::new();
        let done = CertAddCertificateContextToStore(Some(store), cert, CERT_STORE_ADD_ALWAYS, None)
            .and_then(|_| PFXExportCertStoreEx(store, &mut pfx, w!(""), std::ptr::null(), flags))
            .and_then(|_| {
                bytes.resize(pfx.cbData as usize, 0);
                pfx.pbData = bytes.as_mut_ptr();
                PFXExportCertStoreEx(store, &mut pfx, w!(""), std::ptr::null(), flags)
            });
        let _ = CertFreeCertificateContext(Some(cert));
        let _ = CertCloseStore(Some(store), 0);
        done.map(|_| bytes)
    }
}

/// The hub's side of encrypted connections.
pub struct Identity {
    pub cred: SchannelCred,
    pub fingerprint: String,
    key: NCRYPT_KEY_HANDLE,
}

unsafe impl Send for Identity {}
unsafe impl Sync for Identity {}

impl Identity {
    pub fn load(pfx: &[u8]) -> io::Result<Identity> {
        unsafe {
            // Windows' TLS only takes keys that it can open by name, so this one is on the disk while the hub runs.
            let store = PFXImportCertStore(&blob(pfx), w!(""), PKCS12_ALWAYS_CNG_KSP)?;
            let found = CertEnumCertificatesInStore(store, None);
            let _ = CertCloseStore(Some(store), 0);
            if found.is_null() {
                return Err(bad("no certificate"));
            }
            let (mut key, mut owned) = (HCRYPTPROV_OR_NCRYPT_KEY_HANDLE::default(), Default::default());
            let got = CryptAcquireCertificatePrivateKey(found, CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG, None, &mut key, None, Some(&mut owned));
            let cert = CertContext::from_ptr(found.cast::<c_void>());
            got?;
            let key = NCRYPT_KEY_HANDLE(key.0);
            let fingerprint = hash(cert.to_der());
            match SchannelCred::builder().cert(cert).enabled_protocols(&[Protocol::Tls12]).acquire(Direction::Inbound) {
                Ok(cred) => Ok(Identity { cred, fingerprint, key }),
                Err(e) => {
                    let _ = NCryptDeleteKey(key, 0);
                    Err(e)
                }
            }
        }
    }

    /// Takes the key off the disk. Call it when the hub ends.
    pub fn forget(&self) {
        let _ = unsafe { NCryptDeleteKey(self.key, 0) };
    }
}
