use axum::body::Bytes;

const MAX_EVENT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Default)]
pub struct Decoder {
    line: Vec<u8>,
    data: Vec<u8>,
    skip_lf: bool,
    overflow: bool,
}

impl Decoder {
    /// The native proxy passes through the original bytes. Only observers and
    /// protocol adapters consume decoded data fields.
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<Bytes> {
        let mut events = Vec::new();
        for &byte in chunk {
            if std::mem::take(&mut self.skip_lf) && byte == b'\n' {
                continue;
            }
            match byte {
                b'\r' | b'\n' => {
                    self.skip_lf = byte == b'\r';
                    if self.line.is_empty() {
                        if !self.overflow && !self.data.is_empty() {
                            self.data.pop();
                            events.push(Bytes::from(std::mem::take(&mut self.data)));
                        } else {
                            self.data.clear();
                        }
                        self.overflow = false;
                    } else if let Some(data) = self.line.strip_prefix(b"data:") {
                        let data = data.strip_prefix(b" ").unwrap_or(data);
                        if !self.overflow && self.data.len() + data.len() < MAX_EVENT_BYTES {
                            self.data.extend_from_slice(data);
                            self.data.push(b'\n');
                        } else {
                            self.overflow = true;
                        }
                    }
                    self.line.clear();
                }
                _ if self.line.len() < MAX_EVENT_BYTES => self.line.push(byte),
                _ => self.overflow = true,
            }
        }
        events
    }
}
