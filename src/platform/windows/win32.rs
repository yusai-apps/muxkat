pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The text up to the first NUL, or all of it if there is none.
pub fn until_nul(text: &[u16]) -> String {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

/// Call it right after the function that failed, before another one replaces the error.
pub fn last_error() -> String {
    std::io::Error::last_os_error().to_string()
}

/// Turns the zero that Win32 functions return on failure into the reason.
pub fn check(result: i32) -> Result<(), String> {
    if result == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}
