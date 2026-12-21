// SPDX-License-Identifier: GPL-3.0-or-later
//! Match the ISO's SHA-512 crypt format in process, using the same libxcrypt
//! interface as Settings. No shell, arguments, temporary files or logging.
use nk::{Secret, prelude::*};
use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};

#[link(name = "crypt")]
unsafe extern "C" {
    fn crypt_gensalt_rn(
        prefix: *const c_char,
        count: c_ulong,
        rbytes: *const c_char,
        nrbytes: c_int,
        output: *mut c_char,
        output_size: c_int,
    ) -> *mut c_char;
    fn crypt_ra(
        phrase: *const c_char,
        setting: *const c_char,
        data: *mut *mut c_void,
        size: *mut c_int,
    ) -> *mut c_char;
}

// crypt.h includes the terminating NUL in CRYPT_MAX_PASSPHRASE_SIZE.
pub const MAX_BYTES: usize = 511;

pub fn hash(secret: &Secret) -> Option<Secret> {
    if secret.as_str().is_empty() || secret.as_str().len() > MAX_BYTES {
        return None;
    }
    let mut salt = [0 as c_char; 192];
    // SAFETY: libxcrypt supplies fresh randomness. salt has CRYPT_GENSALT_OUTPUT_SIZE bytes.
    let setting = unsafe {
        crypt_gensalt_rn(
            c"$6$".as_ptr(),
            0,
            std::ptr::null(),
            0,
            salt.as_mut_ptr(),
            salt.len() as c_int,
        )
    };
    if setting.is_null() {
        return None;
    }
    // SAFETY: a successful call returned a terminated string in salt.
    derive(secret, unsafe { CStr::from_ptr(setting) })
}
fn derive(secret: &Secret, setting: &CStr) -> Option<Secret> {
    let mut result = None;
    secret.with_c_str(|phrase| {
        let mut data = std::ptr::null_mut();
        let mut size = 0;
        // SAFETY: both inputs are live C strings. libxcrypt allocates its work buffer.
        let out = unsafe { crypt_ra(phrase.as_ptr(), setting.as_ptr(), &mut data, &mut size) };
        if !out.is_null() {
            // SAFETY: out points into the work buffer until it is freed below.
            if let Ok(value) = unsafe { CStr::from_ptr(out) }.to_str()
                && value.starts_with("$6$")
            {
                result = Some(Secret::from(value.to_owned()));
            }
        }
        if !data.is_null() {
            // SAFETY: data and its byte count came from crypt_ra, including on failure.
            unsafe {
                libc::explicit_bzero(data, usize::try_from(size).unwrap_or_default());
                libc::free(data);
            }
        }
    });
    result
}

/// One row of a pair of secret fields: the entry and the button that shows it.
pub struct Field<'a> {
    pub key: &'a str,
    pub label: &'a str,
    pub action: &'a str,
    pub reveal: &'a str,
    pub filled: bool,
    pub visible: bool,
}
pub fn field(look: &nk::WindowStyle, f: Field, width: f64) -> nk::Node {
    let key = f.reveal;
    let hint = format!(
        "{} {}",
        if f.visible { "Ocultar" } else { "Mostrar" },
        f.label.to_lowercase()
    );
    let eye = nk::Button::with_child(
        key,
        &hint,
        key,
        nk::Row::new(
            format!("{key}/face"),
            vec![
                nk::Image::new(
                    format!("{key}/icon"),
                    if f.visible {
                        "nd-view-conceal"
                    } else {
                        "nd-view-reveal"
                    },
                    16.,
                )
                .into(),
            ],
        )
        .align(nk::Align::Center)
        .justify(nk::Justify::Center),
    )
    .width(34.)
    .height(34.)
    .enabled(f.filled)
    .tooltip(hint);
    let controls = nk::Row::new(
        format!("{key}/controls"),
        vec![
            nk::PasswordEntry::new(f.key, f.label, f.action)
                .revealed(f.visible)
                .width(width - 196.)
                .into(),
            eye.into(),
        ],
    )
    .align(nk::Align::Center)
    .gap(nk::Space::S1);
    nk::ListRow::new(
        format!("{key}/row"),
        f.label,
        look.types.style(nk::Type::Body, nk::Weight::Regular),
    )
    .trailing(controls)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn salts_are_fresh_and_the_system_can_verify_the_result() {
        let input = Secret::from("  clave de prueba ñ  ".to_owned());
        let hash1 = hash(&input).unwrap();
        assert_ne!(hash1, hash(&input).unwrap());
        hash1.with_c_str(|setting| {
            assert_eq!(derive(&input, setting).as_ref(), Some(&hash1));
            assert_ne!(
                derive(&Secret::from("otra".to_owned()), setting).as_ref(),
                Some(&hash1)
            );
        });
        assert!(!format!("{hash1:?}").contains("$6$"));
        for bad in [String::new(), "a\0b".into(), "á".repeat(256)] {
            assert!(hash(&Secret::from(bad)).is_none());
        }
    }
}
