//! Native messaging's frames: a message is its length in bytes (4 bytes, little-endian), then that much JSON. The
//! browser and the helper speak them over the helper's standard input and output, and the helper and the app over
//! the pipe, unchanged.

use std::io::{self, ErrorKind, Read, Write};

/// The largest message read. The browser never sends one this big; anything longer isn't one of its messages.
pub const LARGEST_MESSAGE: usize = 16 * 1024 * 1024;

/// The next message's bytes, or `None` once the other side closed between messages.
pub fn read_frame(reader: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut length = [0u8; 4];
    let mut got = 0;
    while got < length.len() {
        match reader.read(&mut length[got..]) {
            Ok(0) if got == 0 => return Ok(None),
            Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
            Ok(read) => got += read,
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let length = u32::from_le_bytes(length) as usize;
    if length > LARGEST_MESSAGE {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            format!("a message of {length} bytes"),
        ));
    }
    let mut message = vec![0u8; length];
    reader.read_exact(&mut message)?;
    Ok(Some(message))
}

/// Writes one message and flushes it.
pub fn write_frame(writer: &mut impl Write, message: &[u8]) -> io::Result<()> {
    let length = u32::try_from(message.len())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "a message too long"))?;
    let mut frame = Vec::with_capacity(4 + message.len());
    frame.extend_from_slice(&length.to_le_bytes());
    frame.extend_from_slice(message);
    writer.write_all(&frame)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn reads_back_what_it_wrote() {
        let mut written = Vec::new();
        write_frame(&mut written, br#"{"type":"hello"}"#).unwrap();
        write_frame(&mut written, b"{}").unwrap();
        assert_eq!(&written[..4], &16u32.to_le_bytes());
        let mut reader = Cursor::new(written);
        assert_eq!(
            read_frame(&mut reader).unwrap().as_deref(),
            Some(&br#"{"type":"hello"}"#[..])
        );
        assert_eq!(
            read_frame(&mut reader).unwrap().as_deref(),
            Some(&b"{}"[..])
        );
        assert_eq!(
            read_frame(&mut reader).unwrap(),
            None,
            "closed between messages"
        );
    }

    #[test]
    fn refuses_a_cut_or_oversized_message() {
        let mut cut = Cursor::new(vec![10, 0, 0, 0, b'{']);
        assert!(read_frame(&mut cut).is_err());
        let mut half_length = Cursor::new(vec![10, 0]);
        assert!(read_frame(&mut half_length).is_err());
        let mut huge = Cursor::new(u32::MAX.to_le_bytes().to_vec());
        assert_eq!(
            read_frame(&mut huge).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
    }
}
