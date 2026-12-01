//! The machine-wide claim on the devices: one named mutex in the global namespace, held by the
//! one Aurion service that drives the devices, whichever user runs it.
#![expect(
    unsafe_code,
    reason = "this module is Aurion's binding to a Windows named mutex"
)]

use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::{HRESULT, PCWSTR};

use crate::pipe::ClaimError;

/// The claim's name in the global namespace, which every session and user sees.
pub(crate) const CLAIM_NAME: &str = r"Global\aurion-service-devices";

/// The claim, held while this value lives; the mutex goes when its last handle closes.
#[derive(Debug)]
pub struct DeviceClaim {
    /// The mutex's handle, held for its life: closing it gives the claim up.
    _held: OwnedHandle,
}

/// Takes the claim named `name`.
///
/// # Errors
///
/// [`ClaimError::Held`] when another process holds it, whatever user runs that process;
/// [`ClaimError::Os`] when the system refuses for another reason.
pub(crate) fn claim_named(name: &str) -> Result<DeviceClaim, ClaimError> {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call; no security attributes.
    let made = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) };
    // SAFETY: reads this thread's last error, which CreateMutexW just set.
    let last = unsafe { GetLastError() };
    match made {
        Ok(handle) => {
            // SAFETY: CreateMutexW just returned this valid handle, and nothing else owns it.
            let owned = unsafe { OwnedHandle::from_raw_handle(handle.0) };
            if last == ERROR_ALREADY_EXISTS {
                drop(owned);
                return Err(ClaimError::Held);
            }
            Ok(DeviceClaim { _held: owned })
        }
        Err(error) if error.code() == HRESULT::from_win32(ERROR_ACCESS_DENIED.0) => {
            Err(ClaimError::Held)
        }
        Err(error) => Err(ClaimError::Os(io::Error::from(error))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that a claim is held once: a second take fails while the first lives, and a
    /// take after it is dropped succeeds.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn a_claim_is_held_once() {
        let name = format!(r"Local\aurion-claim-test-{}", std::process::id());
        let first = claim_named(&name).unwrap();
        assert!(matches!(claim_named(&name), Err(ClaimError::Held)));
        drop(first);
        assert!(claim_named(&name).is_ok());
    }
}
