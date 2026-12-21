//! Minimal HTTPS GET client built on WinHTTP (system TLS and proxy support).
//! Used only for the optional exchange-rate and web-search features.

#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::Networking::WinHttp::{
        WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
        WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption,
        WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_NEVER, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    };

    use super::HttpResponse;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    struct ParsedUrl {
        host: String,
        port: u16,
        path: String,
    }

    fn parse_https_url(url: &str) -> Result<ParsedUrl, String> {
        let rest = url
            .strip_prefix("https://")
            .ok_or_else(|| "Only HTTPS addresses are allowed.".to_string())?;
        if rest.is_empty()
            || rest.len() > 2048
            || rest.contains(['\r', '\n', ' ', '\t', '#'])
        {
            return Err("The address is not valid.".into());
        }
        let (authority, path) = match rest.find('/') {
            Some(index) => (&rest[..index], &rest[index..]),
            None => (rest, "/"),
        };
        if authority.is_empty() || authority.contains('@') {
            return Err("The address is not valid.".into());
        }
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (
                host.to_string(),
                port.parse::<u16>()
                    .map_err(|_| "The address port is not valid.".to_string())?,
            ),
            None => (authority.to_string(), INTERNET_DEFAULT_HTTPS_PORT),
        };
        if host.is_empty()
            || !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return Err("The address host is not valid.".into());
        }
        if !path.starts_with('/') {
            return Err("The address path is not valid.".into());
        }
        Ok(ParsedUrl {
            host,
            port,
            path: path.to_string(),
        })
    }

    /// Perform an HTTPS GET with a hard timeout and a maximum response size.
    /// Redirects are not followed: API endpoints answer directly.
    pub fn http_get(
        url: &str,
        headers: &[(&str, &str)],
        max_bytes: usize,
    ) -> Result<HttpResponse, String> {
        let parsed = parse_https_url(url)?;
        let mut header_text = String::new();
        for (name, value) in headers {
            if name.is_empty()
                || name.contains(['\r', '\n', ':'])
                || value.contains(['\r', '\n'])
            {
                return Err("An HTTP header is not valid.".into());
            }
            header_text.push_str(name);
            header_text.push_str(": ");
            header_text.push_str(value);
            header_text.push_str("\r\n");
        }

        unsafe {
            let agent = wide("Lumen/0.1 (Windows desktop launcher)");
            let mut session = WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                ptr::null(),
                ptr::null(),
                0,
            );
            if session.is_null() {
                session = WinHttpOpen(
                    agent.as_ptr(),
                    WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                    ptr::null(),
                    ptr::null(),
                    0,
                );
            }
            if session.is_null() {
                return Err(format!(
                    "WinHTTP could not start (error {}).",
                    GetLastError()
                ));
            }

            let result = (|| -> Result<HttpResponse, String> {
                WinHttpSetTimeouts(session, 5000, 8000, 8000, 15000);
                let host = wide(&parsed.host);
                let connect = WinHttpConnect(session, host.as_ptr(), parsed.port, 0);
                if connect.is_null() {
                    return Err(format!(
                        "Could not reach {} (error {}).",
                        parsed.host,
                        GetLastError()
                    ));
                }
                let connect_result = (|| -> Result<HttpResponse, String> {
                    let verb = wide("GET");
                    let object = wide(&parsed.path);
                    let accept_types = [ptr::null::<u16>()];
                    let request = WinHttpOpenRequest(
                        connect,
                        verb.as_ptr(),
                        object.as_ptr(),
                        ptr::null(),
                        ptr::null(),
                        accept_types.as_ptr(),
                        WINHTTP_FLAG_SECURE,
                    );
                    if request.is_null() {
                        return Err(format!(
                            "Could not create the HTTPS request (error {}).",
                            GetLastError()
                        ));
                    }
                    let request_result = (|| -> Result<HttpResponse, String> {
                        let policy: u32 = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
                        WinHttpSetOption(
                            request,
                            WINHTTP_OPTION_REDIRECT_POLICY,
                            &policy as *const u32 as *const c_void,
                            4,
                        );
                        let headers_w = if header_text.is_empty() {
                            None
                        } else {
                            Some(wide(&header_text))
                        };
                        let ok = WinHttpSendRequest(
                            request,
                            headers_w.as_ref().map_or(ptr::null(), |h| h.as_ptr()),
                            u32::MAX,
                            ptr::null(),
                            0,
                            0,
                            0,
                        );
                        if ok == 0 {
                            return Err(format!(
                                "The request could not be sent (error {}).",
                                GetLastError()
                            ));
                        }
                        if WinHttpReceiveResponse(request, ptr::null_mut()) == 0 {
                            return Err(format!(
                                "No response was received (error {}).",
                                GetLastError()
                            ));
                        }
                        let mut status: u32 = 0;
                        let mut status_size: u32 = 4;
                        let ok = WinHttpQueryHeaders(
                            request,
                            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                            ptr::null(),
                            &mut status as *mut u32 as *mut c_void,
                            &mut status_size,
                            ptr::null_mut(),
                        );
                        if ok == 0 {
                            return Err(format!(
                                "Could not read the HTTP status (error {}).",
                                GetLastError()
                            ));
                        }
                        let mut body: Vec<u8> = Vec::new();
                        let mut chunk = [0u8; 16 * 1024];
                        loop {
                            let mut read: u32 = 0;
                            if WinHttpReadData(
                                request,
                                chunk.as_mut_ptr() as *mut c_void,
                                chunk.len() as u32,
                                &mut read,
                            ) == 0
                            {
                                return Err(format!(
                                    "The response could not be read (error {}).",
                                    GetLastError()
                                ));
                            }
                            if read == 0 {
                                break;
                            }
                            if body.len() + read as usize > max_bytes {
                                return Err("The response was too large.".into());
                            }
                            body.extend_from_slice(&chunk[..read as usize]);
                        }
                        Ok(HttpResponse {
                            status: status as u16,
                            body,
                        })
                    })();
                    WinHttpCloseHandle(request);
                    request_result
                })();
                WinHttpCloseHandle(connect);
                connect_result
            })();
            WinHttpCloseHandle(session);
            result
        }
    }
}

#[cfg(target_os = "windows")]
pub use platform::http_get;

#[cfg(test)]
mod tests {
    #[cfg(target_os = "windows")]
    #[test]
    fn rejects_non_https_and_bad_hosts() {
        assert!(super::http_get("http://example.com/", &[], 1024).is_err());
        assert!(super::http_get("https://", &[], 1024).is_err());
        assert!(super::http_get("https://bad host/path", &[], 1024).is_err());
        assert!(super::http_get("https://user@example.com/", &[], 1024).is_err());
    }
}
