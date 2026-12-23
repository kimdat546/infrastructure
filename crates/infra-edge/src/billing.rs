//! A fresh, single-use instance per owner read. Prefix fields cannot contain LF;
//! the rest is the original provider body, not reserialized binary64 numbers.
use std::cell::RefCell;

const MAX: usize = (1 << 20) + 8192;

thread_local! {
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

#[unsafe(no_mangle)]
pub extern "C" fn billing_input(len: u32) -> *mut u8 {
    BUFFER.with(|b| {
        let mut b = b.borrow_mut();
        if len as usize > MAX {
            b.clear();
            return std::ptr::null_mut();
        }
        b.resize(len as usize, 0);
        b.as_mut_ptr()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn billing_project() -> u64 {
    BUFFER
        .with(|b| {
            let bytes = b.take();
            let mut parts = bytes.splitn(4, |b| *b == b'\n');
            let account = std::str::from_utf8(parts.next()?).ok()?;
            let token = std::str::from_utf8(parts.next()?).ok()?;
            let at = std::str::from_utf8(parts.next()?).ok()?;
            infra_finops_json::wire::dashboard_monthly(parts.next()?, account, token, at)
        })
        .map_or(0, super::output)
}
